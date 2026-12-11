use crate::engine::{Position, Renderer, SequenceEdit};
use crate::model::Project;
use alsa::pcm::{Access, Format, HwParams, IoFormat, PCM};
use alsa::{Direction, ValueOr};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const CHANNELS: u32 = 2;
const SAMPLE_RATE: u32 = 48_000;
const PERIOD: i64 = 256;
const BUFFER: i64 = 1024;

pub enum Command {
    Play,
    Stop,
    Update(Arc<Project>, SequenceEdit),
}

#[derive(Clone, Debug)]
pub struct DeviceOption {
    pub name: String,
    pub description: Option<String>,
}

/// Playback PCMs offered by the ALSA configuration, `default` first.
pub fn playback_devices() -> Vec<DeviceOption> {
    let mut devices: Vec<DeviceOption> = Vec::new();
    if let Ok(hints) = alsa::device_name::HintIter::new_str(None, "pcm") {
        for hint in hints {
            if matches!(hint.direction, Some(Direction::Capture)) {
                continue;
            }
            let Some(name) = hint.name else {
                continue;
            };
            let name = name.trim().to_string();
            if name.is_empty() || devices.iter().any(|device| device.name == name) {
                continue;
            }
            let description = hint
                .desc
                .map(|desc| desc.replace('\n', " ").trim().to_string())
                .filter(|desc| !desc.is_empty());
            devices.push(DeviceOption { name, description });
        }
    }
    if !devices.iter().any(|device| device.name == "default") {
        devices.push(DeviceOption {
            name: "default".into(),
            description: Some("ALSA default device".into()),
        });
    }
    devices.sort_by(|a, b| {
        let a_default = a.name == "default";
        let b_default = b.name == "default";
        b_default.cmp(&a_default).then_with(|| a.name.cmp(&b.name))
    });
    devices
}

#[derive(Clone, Debug, Default)]
pub struct AudioInfo {
    pub rate: u32,
}

const NO_BAR: u32 = u32::MAX;

pub struct Status {
    running: AtomicBool,
    bar: AtomicU32,
    beat: AtomicU32,
    phase_bits: AtomicU32,
    repeat: AtomicU32,
    repeats: AtomicU32,
}

impl Default for Status {
    /// Starts stopped, so the UI shows no playing bar until the audio thread
    /// publishes, or ever, if the device fails to open.
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            bar: AtomicU32::new(NO_BAR),
            beat: AtomicU32::new(0),
            phase_bits: AtomicU32::new(0),
            repeat: AtomicU32::new(0),
            repeats: AtomicU32::new(0),
        }
    }
}

impl Status {
    pub fn position(&self) -> Position {
        let bar = self.bar.load(Ordering::Relaxed);
        Position {
            running: self.running.load(Ordering::Relaxed),
            bar: if bar == NO_BAR {
                None
            } else {
                Some(bar as usize)
            },
            beat: self.beat.load(Ordering::Relaxed),
            phase: f32::from_bits(self.phase_bits.load(Ordering::Relaxed)),
            repeat: self.repeat.load(Ordering::Relaxed),
            repeats: self.repeats.load(Ordering::Relaxed),
        }
    }

    fn publish(&self, position: Position) {
        self.running.store(position.running, Ordering::Relaxed);
        self.bar.store(
            position.bar.map_or(NO_BAR, |bar| bar as u32),
            Ordering::Relaxed,
        );
        self.beat.store(position.beat, Ordering::Relaxed);
        self.phase_bits
            .store(position.phase.to_bits(), Ordering::Relaxed);
        self.repeat.store(position.repeat, Ordering::Relaxed);
        self.repeats.store(position.repeats, Ordering::Relaxed);
    }
}

pub struct Audio {
    pub status: Arc<Status>,
    pub info: Arc<Mutex<AudioInfo>>,
    pub error: Arc<Mutex<Option<String>>>,
    tx: Sender<Command>,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Audio {
    pub fn spawn(device: String, project: Arc<Project>) -> Self {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Status::default());
        let info = Arc::new(Mutex::new(AudioInfo::default()));
        let error = Arc::new(Mutex::new(None));
        let shutdown = Arc::new(AtomicBool::new(false));

        let thread_status = status.clone();
        let thread_info = info.clone();
        let thread_error = error.clone();
        let thread_shutdown = shutdown.clone();
        let handle = thread::Builder::new()
            .name("nate-audio".into())
            .spawn(move || {
                audio_loop(
                    device,
                    project,
                    thread_status,
                    thread_info,
                    thread_error,
                    rx,
                    thread_shutdown,
                )
            })
            .ok();

        Self {
            status,
            info,
            error,
            tx,
            shutdown,
            handle,
        }
    }

    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }

    /// Releases the current device before opening `device`, so switching
    /// between names for the same hardware does not fail with EBUSY.
    pub fn reopen(&mut self, device: String, project: Arc<Project>) {
        self.close();
        *self = Self::spawn(device, project);
    }

    fn close(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        let _ = self.tx.send(Command::Stop);

        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.close();
    }
}

/// Sample formats in order of preference. Each is native-endian.
#[derive(Clone, Copy, Debug)]
enum SampleFormat {
    I16,
    I32,
    F32,
}

impl SampleFormat {
    const PREFERENCE: [SampleFormat; 3] = [Self::I16, Self::I32, Self::F32];

    fn alsa(self) -> Format {
        match self {
            Self::I16 => i16::FORMAT,
            Self::I32 => i32::FORMAT,
            Self::F32 => f32::FORMAT,
        }
    }
}

trait Sample: IoFormat + Default {
    /// Converts a sample in -1.0..=1.0.
    fn from_unit(value: f32) -> Self;
}

impl Sample for i16 {
    fn from_unit(value: f32) -> Self {
        (value * i16::MAX as f32).round() as i16
    }
}

impl Sample for i32 {
    fn from_unit(value: f32) -> Self {
        (f64::from(value) * f64::from(i32::MAX)).round() as i32
    }
}

impl Sample for f32 {
    fn from_unit(value: f32) -> Self {
        value
    }
}

struct Stream {
    pcm: PCM,
    rate: u32,
    channels: usize,
    format: SampleFormat,
    period: i64,
    buffer: i64,
}

fn audio_loop(
    device: String,
    project: Arc<Project>,
    status: Arc<Status>,
    info: Arc<Mutex<AudioInfo>>,
    error: Arc<Mutex<Option<String>>>,
    rx: Receiver<Command>,
    shutdown: Arc<AtomicBool>,
) {
    let stream = match open_device(&device) {
        Ok(stream) => stream,
        Err(message) => {
            *error.lock().unwrap() = Some(message);
            return;
        }
    };
    *info.lock().unwrap() = AudioInfo { rate: stream.rate };
    *error.lock().unwrap() = None;

    let renderer = Renderer::new(stream.rate, project);
    let streamed = match stream.format {
        SampleFormat::I16 => play::<i16>(&stream, renderer, &status, &error, &rx, &shutdown),
        SampleFormat::I32 => play::<i32>(&stream, renderer, &status, &error, &rx, &shutdown),
        SampleFormat::F32 => play::<f32>(&stream, renderer, &status, &error, &rx, &shutdown),
    };

    if let Err(message) = streamed {
        *error.lock().unwrap() = Some(message);
    }

    status.publish(Position::stopped());
}

fn play<S: Sample>(
    stream: &Stream,
    mut renderer: Renderer,
    status: &Status,
    error: &Mutex<Option<String>>,
    rx: &Receiver<Command>,
    shutdown: &AtomicBool,
) -> Result<(), String> {
    let Stream { pcm, channels, .. } = stream;
    let frames = stream.period.max(32) as usize;
    let mut mono = vec![0.0f32; frames];
    let mut out = vec![S::default(); frames * channels];
    let io = pcm
        .io_checked::<S>()
        .map_err(|err| format!("{:?} stream: {err}", stream.format))?;
    let mut showing_write_error = false;

    while !shutdown.load(Ordering::Relaxed) {
        loop {
            match rx.try_recv() {
                Ok(Command::Play) => renderer.play(),
                Ok(Command::Stop) => renderer.stop(),
                Ok(Command::Update(project, edit)) => renderer.set_project(project, edit),
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }

        renderer.render(&mut mono);

        for (frame, sample) in out.chunks_exact_mut(*channels).zip(&mono) {
            frame.fill(S::from_unit(*sample));
        }

        let mut offset = 0usize;

        while offset < frames {
            match io.writei(&out[offset * channels..]) {
                Ok(0) => thread::sleep(Duration::from_millis(1)),
                Ok(written) => {
                    offset += written;

                    if showing_write_error {
                        *error.lock().unwrap() = None;
                        showing_write_error = false;
                    }
                }
                Err(err) => {
                    let errno = err.errno();
                    let recovered = pcm.recover(errno, true).is_ok();

                    if !recovered && pcm.prepare().is_err() {
                        return Err(format!("ALSA device failed: {err}"));
                    }

                    if !matches!(
                        errno,
                        libc_errno::EINTR | libc_errno::EPIPE | libc_errno::ESTRPIPE
                    ) {
                        *error.lock().unwrap() = Some(format!("ALSA write: {err}"));
                        showing_write_error = true;
                    }
                }
            }
        }

        let delay = pcm.delay().unwrap_or(stream.buffer).max(0) as u64;
        status.publish(renderer.position_at(renderer.frame().saturating_sub(delay)));
    }

    Ok(())
}

/// Errno values `snd_pcm_recover` handles silently: interrupted, underrun,
/// suspended.
mod libc_errno {
    pub const EINTR: i32 = 4;
    pub const EPIPE: i32 = 32;
    pub const ESTRPIPE: i32 = 86;
}

fn open_device(name: &str) -> Result<Stream, String> {
    let pcm = PCM::new(name, Direction::Playback, false)
        .map_err(|err| format!("open PCM '{name}': {err}"))?;

    {
        let hwp = HwParams::any(&pcm).map_err(|err| format!("hw params: {err}"))?;
        hwp.set_access(Access::RWInterleaved)
            .map_err(|err| format!("access: {err}"))?;
        hwp.set_channels_near(CHANNELS)
            .map_err(|err| format!("channels: {err}"))?;
        let format = SampleFormat::PREFERENCE
            .into_iter()
            .find(|format| hwp.test_format(format.alsa()).is_ok())
            .ok_or("format: device takes none of S16, S32, FLOAT")?;
        hwp.set_format(format.alsa())
            .map_err(|err| format!("format: {err}"))?;
        hwp.set_rate(SAMPLE_RATE, ValueOr::Nearest)
            .map_err(|err| format!("sample rate: {err}"))?;
        hwp.set_period_size_near(PERIOD, ValueOr::Nearest)
            .map_err(|err| format!("period: {err}"))?;
        hwp.set_buffer_size_near(BUFFER)
            .map_err(|err| format!("buffer: {err}"))?;
        pcm.hw_params(&hwp)
            .map_err(|err| format!("apply hw params: {err}"))?;
    }

    let (rate, channels, format, period, buffer) = {
        let hwp = pcm
            .hw_params_current()
            .map_err(|err| format!("read hw params: {err}"))?;
        let format = hwp.get_format().map_err(|err| format!("format: {err}"))?;
        (
            hwp.get_rate().map_err(|err| format!("rate: {err}"))?,
            hwp.get_channels()
                .map_err(|err| format!("channels: {err}"))? as usize,
            SampleFormat::PREFERENCE
                .into_iter()
                .find(|candidate| candidate.alsa() == format)
                .ok_or_else(|| format!("format: device chose {format:?}"))?,
            hwp.get_period_size()
                .map_err(|err| format!("period: {err}"))?,
            hwp.get_buffer_size()
                .map_err(|err| format!("buffer: {err}"))?,
        )
    };

    {
        let swp = pcm
            .sw_params_current()
            .map_err(|err| format!("sw params: {err}"))?;
        swp.set_start_threshold(1)
            .and_then(|()| pcm.sw_params(&swp))
            .map_err(|err| format!("start threshold: {err}"))?;
    }

    Ok(Stream {
        pcm,
        rate,
        channels,
        format,
        period,
        buffer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if condition() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn null_device_opens_and_plays() {
        let audio = Audio::spawn("null".into(), Arc::new(Project::default()));
        assert!(
            wait_until(
                || audio.info.lock().unwrap().rate > 0 || audio.error.lock().unwrap().is_some()
            ),
            "audio thread did not report"
        );
        assert!(
            audio.error.lock().unwrap().is_none(),
            "unexpected error: {:?}",
            audio.error.lock().unwrap()
        );
        let info = audio.info.lock().unwrap().clone();
        assert_eq!(info.rate, 48_000);
        audio.send(Command::Play);
        assert!(
            wait_until(|| audio.status.position().running),
            "did not start playing"
        );
        audio.send(Command::Stop);
        assert!(
            wait_until(|| !audio.status.position().running),
            "did not stop"
        );
    }

    #[test]
    fn status_starts_stopped_without_a_bar() {
        assert_eq!(Status::default().position(), Position::stopped());
    }

    #[test]
    fn bogus_device_leaves_no_playing_bar() {
        let audio = Audio::spawn("no-such-pcm-device".into(), Arc::new(Project::default()));
        assert!(wait_until(|| audio.error.lock().unwrap().is_some()));
        assert_eq!(audio.status.position().bar, None);
    }

    #[test]
    fn reopen_releases_and_reopens_the_device() {
        let mut audio = Audio::spawn("null".into(), Arc::new(Project::default()));
        assert!(wait_until(|| audio.info.lock().unwrap().rate > 0));
        audio.reopen("null".into(), Arc::new(Project::default()));
        assert!(wait_until(|| audio.info.lock().unwrap().rate > 0));
        assert!(audio.error.lock().unwrap().is_none());
    }

    #[test]
    fn device_list_is_usable() {
        let devices = playback_devices();
        assert!(!devices.is_empty());
        assert_eq!(devices[0].name, "default");
        let unique: std::collections::HashSet<_> = devices.iter().map(|d| &d.name).collect();
        assert_eq!(unique.len(), devices.len());
    }

    #[test]
    fn bogus_device_reports_error() {
        let audio = Audio::spawn("no-such-pcm-device".into(), Arc::new(Project::default()));
        assert!(
            wait_until(|| audio.error.lock().unwrap().is_some()),
            "expected an error"
        );
    }
}
