use crate::model::{Accent, Project};
use std::ops::Range;
use std::sync::Arc;

const CLICK_SECS: f32 = 0.045;
/// Amplitude at full volume. Above 1.0, so the top of the control is louder
/// than the click waves alone.
const MAX_GAIN: f32 = 2.0;

/// Where playback is in the bar it plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayingBar {
    pub index: usize,
    pub beat: u32,
    /// Fractional progress through the current beat, 0.0..1.0.
    pub phase: f32,
    /// One-based pass through the bar.
    pub pass: u32,
    /// Total passes of the bar.
    pub passes: u32,
}

/// The playing bar, or `None` while stopped.
pub type Position = Option<PlayingBar>;

/// How an edit moved the bars, so playback stays on the bar it was playing.
#[derive(Clone, Debug)]
pub enum SequenceEdit {
    /// No bar moved.
    InPlace,
    /// A bar was inserted at this index.
    Inserted(usize),
    /// The bars in this range were removed.
    Removed(Range<usize>),
}

impl SequenceEdit {
    /// The index `bar` has after the edit. A removed bar maps to the bar that
    /// took its place.
    fn remap(&self, bar: usize) -> usize {
        match self {
            Self::Inserted(at) if bar >= *at => bar + 1,
            Self::Removed(range) if bar >= range.end => bar - range.len(),
            Self::Removed(range) if range.contains(&bar) => range.start,
            _ => bar,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClickClass {
    Strong,
    Normal,
    Sub,
}

struct ClickBank {
    strong: Vec<f32>,
    normal: Vec<f32>,
    sub: Vec<f32>,
}

impl ClickBank {
    fn new(sample_rate: u32) -> Self {
        Self {
            strong: click_wave(sample_rate, 1760.0, 0.85, 60.0, 0.35),
            normal: click_wave(sample_rate, 1320.0, 0.55, 85.0, 0.20),
            sub: click_wave(sample_rate, 2640.0, 0.18, 150.0, 0.08),
        }
    }

    fn get(&self, class: ClickClass) -> &[f32] {
        match class {
            ClickClass::Strong => &self.strong,
            ClickClass::Normal => &self.normal,
            ClickClass::Sub => &self.sub,
        }
    }
}

fn click_wave(sample_rate: u32, freq: f32, amp: f32, decay: f32, noise_amp: f32) -> Vec<f32> {
    let len = (sample_rate as f32 * CLICK_SECS) as usize;
    let mut out = Vec::with_capacity(len);
    let mut rng: u32 = 0x9E37_79B9;
    for i in 0..len {
        let t = i as f32 / sample_rate as f32;
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        let noise = (rng >> 8) as f32 / 8_388_608.0 - 1.0;
        let env = (-t * decay).exp();
        let tone = (std::f32::consts::TAU * freq * t).sin() * 0.75
            + (std::f32::consts::TAU * freq * 2.0 * t).sin() * 0.25;
        let transient = noise * (-t * 1200.0).exp() * noise_amp;
        let attack = (t * 8000.0).min(1.0);
        out.push((tone * env * amp + transient) * attack);
    }
    out
}

struct ActiveClick {
    class: ClickClass,
    start: u64,
}

struct PrevBar {
    start: i64,
    idx: usize,
    beat_len: f64,
    beats: u32,
    repeat_idx: u32,
    repeats: u32,
}

pub struct Renderer {
    pub sample_rate: u32,
    project: Arc<Project>,
    frame: u64,
    playing: bool,
    bar_idx: usize,
    repeat_idx: u32,
    beat_idx: u32,
    sub_idx: u32,
    /// First frame of the current bar. A slower tempo re-anchors the bar on
    /// its last click, which can put its start before the stream's first
    /// frame, so it is signed.
    bar_start: i64,
    beat_len: f64,
    prev_bar: Option<PrevBar>,
    next_event: u64,
    bank: ClickBank,
    gain: f32,
    active: Vec<ActiveClick>,
    #[cfg(test)]
    pub(crate) events: Vec<(u64, ClickClass)>,
}

impl Renderer {
    pub fn new(sample_rate: u32, project: Arc<Project>) -> Self {
        let gain = gain_for(project.volume);
        let mut renderer = Self {
            sample_rate,
            project,
            frame: 0,
            playing: false,
            bar_idx: 0,
            repeat_idx: 0,
            beat_idx: 0,
            sub_idx: 0,
            bar_start: 0,
            beat_len: 0.0,
            prev_bar: None,
            next_event: 0,
            bank: ClickBank::new(sample_rate),
            gain,
            active: Vec::new(),
            #[cfg(test)]
            events: Vec::new(),
        };
        renderer.load_bar();
        renderer
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// Sets the master gain without touching the bar grid.
    pub fn set_volume(&mut self, volume: f32) {
        self.gain = gain_for(volume);
    }

    pub fn set_project(&mut self, project: Arc<Project>, edit: SequenceEdit) {
        let old_beat_len = self.beat_len;
        let old_divisions = self.project.subdivision.divisions();
        self.project = project;
        self.gain = gain_for(self.project.volume);
        self.bar_idx = edit.remap(self.bar_idx);

        if let Some(prev) = &mut self.prev_bar {
            prev.idx = edit.remap(prev.idx);
        }

        if self.playing {
            self.apply_live(old_beat_len, old_divisions);
        } else {
            self.load_bar();
        }
    }

    /// Applies a project edit without waiting for the next bar line. The grid
    /// is re-anchored on the last click that played in the old grid, so the
    /// remaining time in the current beat follows the new tempo.
    fn apply_live(&mut self, old_beat_len: f64, old_divisions: u32) {
        // Removing the playing bar and all after it continues with the first.
        self.bar_idx %= self.project.bars.len();
        self.beat_len = self.sample_rate as f64 * 60.0 / self.bar().bpm;
        let beats = self.beats();
        let repeats = self.bar().repeats.count();
        self.repeat_idx = self.repeat_idx.min(repeats - 1);
        let divisions = self.project.subdivision.divisions();
        let clicks_played = self.beat_idx as u64 * old_divisions as u64 + self.sub_idx as u64;

        if clicks_played == 0 {
            // No beat has played in this bar yet.
            self.next_event = stream_frame(self.bar_start);
            return;
        }

        let last_click = clicks_played - 1;
        let last_beat = last_click as f64 / old_divisions as f64;
        let last_time = self.bar_start + (last_beat * old_beat_len).round() as i64;

        if last_beat >= beats as f64 {
            // The new meter ends this bar before the current position, so the
            // next bar starts now.
            self.end_bar();
            self.bar_start = self.frame as i64;
            self.next_event = self.frame;
            return;
        }

        self.bar_start = last_time - (last_beat * self.beat_len).round() as i64;
        let next_click = (last_beat * divisions as f64).floor() as u64 + 1;

        if next_click >= beats as u64 * divisions as u64 {
            // The bar line is the next event; the render loop ends the bar
            // there and fires the next downbeat.
            self.beat_idx = beats;
            self.sub_idx = 0;
            self.next_event = self.frame_at(beats as f64);
        } else {
            self.beat_idx = (next_click / divisions as u64) as u32;
            self.sub_idx = (next_click % divisions as u64) as u32;
            self.next_event = self.frame_at(next_click as f64 / divisions as f64);
        }

        self.next_event = self.next_event.max(self.frame);
    }

    pub fn play(&mut self) {
        if self.playing {
            return;
        }
        self.playing = true;
        self.bar_idx = 0;
        self.repeat_idx = 0;
        self.beat_idx = 0;
        self.sub_idx = 0;
        self.bar_start = self.frame as i64;
        self.prev_bar = None;
        self.load_bar();
        self.next_event = self.frame;
    }

    pub fn stop(&mut self) {
        self.playing = false;
    }

    fn bar(&self) -> &crate::model::Bar {
        &self.project.bars[self.bar_idx]
    }

    fn beats(&self) -> u32 {
        self.bar().meter.beats as u32
    }

    /// The stream frame `beats` beats after the start of the current bar.
    fn frame_at(&self, beats: f64) -> u64 {
        stream_frame(self.bar_start + (beats * self.beat_len).round() as i64)
    }

    fn load_bar(&mut self) {
        self.bar_idx = self.bar_idx.min(self.project.bars.len() - 1);
        self.beat_len = self.sample_rate as f64 * 60.0 / self.bar().bpm;
    }

    fn class_for_event(&self) -> Option<ClickClass> {
        let accent = self
            .bar()
            .accents
            .get(self.beat_idx as usize)
            .copied()
            .unwrap_or(Accent::Normal);
        if accent == Accent::Muted {
            return None;
        }
        if self.sub_idx == 0 {
            Some(match accent {
                Accent::Strong => ClickClass::Strong,
                _ => ClickClass::Normal,
            })
        } else {
            Some(ClickClass::Sub)
        }
    }

    fn advance(&mut self) {
        let divisions = self.project.subdivision.divisions();
        self.sub_idx += 1;

        if self.sub_idx >= divisions {
            self.sub_idx = 0;
            self.beat_idx += 1;
        }

        // After the last beat, the next event is the bar line; the render
        // loop ends the bar there, so edits until then still change it.
        let offset = self.beat_idx as f64 * self.beat_len
            + (self.sub_idx as f64 / divisions as f64) * self.beat_len;
        self.next_event = stream_frame(self.bar_start + offset.round() as i64);
    }

    fn end_bar(&mut self) {
        let beats = self.beats();
        let repeats = self.bar().repeats.count();
        let bar_len = (beats as f64 * self.beat_len).round() as i64;
        self.prev_bar = Some(PrevBar {
            start: self.bar_start,
            idx: self.bar_idx,
            beat_len: self.beat_len,
            beats,
            repeat_idx: self.repeat_idx,
            repeats,
        });
        self.bar_start += bar_len;
        self.beat_idx = 0;
        self.sub_idx = 0;

        if self.repeat_idx + 1 < repeats {
            self.repeat_idx += 1;
        } else {
            self.repeat_idx = 0;
            self.bar_idx = (self.bar_idx + 1) % self.project.bars.len();
        }

        self.load_bar();
    }

    /// Renders mono samples into `out`, advancing the stream clock. Clicks
    /// that started before a stop ring out instead of being cut off.
    pub fn render(&mut self, out: &mut [f32]) {
        for sample in out.iter_mut() {
            while self.playing && self.frame >= self.next_event {
                if self.beat_idx >= self.beats() {
                    self.end_bar();
                    continue;
                }

                if let Some(class) = self.class_for_event() {
                    self.active.push(ActiveClick {
                        class,
                        start: self.frame,
                    });
                    #[cfg(test)]
                    self.events.push((self.frame, class));
                }

                self.advance();
            }

            let mut value = 0.0f32;

            for click in &self.active {
                let wave = self.bank.get(click.class);
                let idx = (self.frame - click.start) as usize;
                if idx < wave.len() {
                    value += wave[idx];
                }
            }

            *sample = (value * self.gain).clamp(-1.0, 1.0);
            self.frame += 1;
        }

        self.active
            .retain(|click| (self.frame - click.start) < self.bank.get(click.class).len() as u64);
    }

    /// Maps an absolute frame position (e.g. what the device is currently
    /// playing, accounting for its delay) to a musical position.
    pub fn position_at(&self, frame: u64) -> Position {
        if !self.playing {
            return None;
        }

        if let Some(prev) = &self.prev_bar
            && (frame as i64) < self.bar_start
            && frame as i64 >= prev.start
        {
            return Some(position_in(
                prev.start,
                prev.beat_len,
                prev.beats,
                prev.idx,
                prev.repeat_idx,
                prev.repeats,
                frame,
            ));
        }

        Some(position_in(
            self.bar_start,
            self.beat_len,
            self.beats(),
            self.bar_idx,
            self.repeat_idx,
            self.bar().repeats.count(),
            frame,
        ))
    }
}

fn gain_for(volume: f32) -> f32 {
    MAX_GAIN * volume.clamp(0.0, 1.0)
}

/// Clamps a frame computed from a bar start to the stream, which begins at 0.
fn stream_frame(frame: i64) -> u64 {
    u64::try_from(frame).unwrap_or(0)
}

fn position_in(
    start: i64,
    beat_len: f64,
    beats: u32,
    bar_idx: usize,
    repeat_idx: u32,
    repeats: u32,
    frame: u64,
) -> PlayingBar {
    let rel = (frame as i64 - start).max(0) as f64;
    let pos = if beat_len > 0.0 { rel / beat_len } else { 0.0 };
    let beat = (pos.floor() as u32).min(beats.saturating_sub(1));
    PlayingBar {
        index: bar_idx,
        beat,
        phase: (pos - beat as f64).clamp(0.0, 0.9999) as f32,
        pass: (repeat_idx + 1).min(repeats),
        passes: repeats,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Bar, Meter, Repeats, Subdivision};
    use std::sync::Arc;

    const SR: u32 = 48_000;

    fn project(bars: Vec<Bar>) -> Arc<Project> {
        Arc::new(Project {
            bars,
            subdivision: Subdivision::Off,
            device: "null".into(),
            volume: 0.5,
        })
    }

    fn render_chunks(renderer: &mut Renderer, total: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; total];
        let mut buf = vec![0.0f32; 256];
        let mut done = 0;
        while done < total {
            let n = (total - done).min(buf.len());
            renderer.render(&mut buf[..n]);
            out[done..done + n].copy_from_slice(&buf[..n]);
            done += n;
        }
        out
    }

    fn events(renderer: &Renderer) -> Vec<u64> {
        renderer.events.iter().map(|(f, _)| *f).collect()
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }

    #[test]
    fn four_four_at_120_clicks_on_the_beat() {
        let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
        renderer.play();
        render_chunks(&mut renderer, 8 * 24_000);
        assert_eq!(
            events(&renderer),
            vec![0, 24_000, 48_000, 72_000, 96_000, 120_000, 144_000, 168_000]
        );
    }

    #[test]
    fn a_bar_repeats_before_the_sequence_advances() {
        let mut first = Bar::new(Meter::new(4, 4), 120.0);
        first.repeats = Repeats::from(2);
        let second = Bar::new(Meter::new(3, 4), 120.0);
        let mut renderer = Renderer::new(SR, project(vec![first, second]));
        renderer.play();
        render_chunks(&mut renderer, 100_000);

        let current = renderer.position_at(100_000).expect("playing");
        assert_eq!((current.index, current.pass, current.passes), (0, 2, 2));
        let previous = renderer.position_at(95_000).expect("playing");
        assert_eq!((previous.index, previous.pass, previous.passes), (0, 1, 2));

        render_chunks(&mut renderer, 170_000);
        assert_eq!(
            events(&renderer),
            vec![
                0, 24_000, 48_000, 72_000, 96_000, 120_000, 144_000, 168_000, 192_000, 216_000,
                240_000, 264_000
            ]
        );
    }

    #[test]
    fn lowering_repeats_while_playing_advances_at_the_bar_line() {
        let mut first = Bar::new(Meter::new(4, 4), 120.0);
        first.repeats = Repeats::from(3);
        let second = Bar::new(Meter::new(3, 4), 120.0);
        let mut renderer = Renderer::new(SR, project(vec![first, second]));
        renderer.play();
        render_chunks(&mut renderer, 100_000);

        let mut shortened = Bar::new(Meter::new(4, 4), 120.0);
        shortened.repeats = Repeats::ONE;
        renderer.set_project(
            project(vec![shortened, Bar::new(Meter::new(3, 4), 120.0)]),
            SequenceEdit::InPlace,
        );
        let current = renderer.position_at(100_000).expect("playing");
        assert_eq!((current.pass, current.passes), (1, 1));

        render_chunks(&mut renderer, 100_000);
        let next = renderer.position_at(200_000).expect("playing");
        assert_eq!((next.index, next.pass, next.passes), (1, 1, 1));
        assert!((next.phase - 8000.0 / 24_000.0).abs() < 1e-4);
    }

    #[test]
    fn meter_and_tempo_changes() {
        let bars = vec![
            Bar::new(Meter::new(4, 4), 120.0),
            Bar::new(Meter::new(3, 4), 90.0),
            Bar::new(Meter::new(7, 8), 140.0),
        ];
        let mut renderer = Renderer::new(SR, project(bars));
        renderer.play();
        render_chunks(&mut renderer, 16 * 24_000);
        let mut want = vec![
            0, 24_000, 48_000, 72_000, // 4/4 @ 120
            96_000, 128_000, 160_000, // 3/4 @ 90
        ];
        for k in 0..7u64 {
            want.push(192_000 + (k as f64 * 20_571.428_571_428_572).round() as u64);
        }
        want.push(336_000); // loop back to 4/4 @ 120
        want.push(360_000);
        assert_eq!(events(&renderer), want);
    }

    #[test]
    fn subdivisions_split_the_beat() {
        for (sub, step) in [
            (Subdivision::Eighth, 12_000u64),
            (Subdivision::Triplet, 8_000),
            (Subdivision::Sixteenth, 6_000),
        ] {
            let mut p = (*project(vec![Bar::new(Meter::new(4, 4), 120.0)])).clone();
            p.subdivision = sub;
            let mut renderer = Renderer::new(SR, Arc::new(p));
            renderer.play();
            render_chunks(&mut renderer, 24_000 * 2);
            let want: Vec<u64> = (0..(48_000 / step)).map(|k| k * step).collect();
            assert_eq!(events(&renderer), want, "{sub:?}");
        }
    }

    #[test]
    fn muted_beats_are_silent_strong_beats_are_loud() {
        let mut bar = Bar::new(Meter::new(4, 4), 120.0);
        bar.accents = vec![Accent::Strong, Accent::Muted, Accent::Normal, Accent::Muted];
        let mut renderer = Renderer::new(SR, project(vec![bar]));
        renderer.play();
        let audio = render_chunks(&mut renderer, 4 * 24_000);
        assert_eq!(events(&renderer), vec![0, 48_000]);
        let strong = peak(&audio[0..2_000]);
        let normal = peak(&audio[48_000..50_000]);
        assert!(strong > normal * 1.2, "strong {strong} normal {normal}");
        assert!(peak(&audio[24_000..26_000]) < 0.001);
    }

    #[test]
    fn tempo_change_applies_to_the_current_beat() {
        let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
        renderer.play();
        render_chunks(&mut renderer, 30_000);
        renderer.set_project(
            project(vec![Bar::new(Meter::new(4, 4), 240.0)]),
            SequenceEdit::InPlace,
        );
        let pos = renderer.position_at(30_000).expect("playing");
        assert_eq!((pos.index, pos.beat), (0, 1));
        assert!((pos.phase - 0.5).abs() < 1e-4, "phase {}", pos.phase);
        render_chunks(&mut renderer, 120_000);
        assert_eq!(
            events(&renderer),
            vec![
                0, 24_000, 36_000, 48_000, 60_000, 72_000, 84_000, 96_000, 108_000, 120_000,
                132_000, 144_000
            ]
        );
    }

    #[test]
    fn slowing_down_near_the_stream_start_keeps_the_beat() {
        let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
        renderer.play();
        render_chunks(&mut renderer, 30_000);
        renderer.set_project(
            project(vec![Bar::new(Meter::new(4, 4), 20.0)]),
            SequenceEdit::InPlace,
        );
        render_chunks(&mut renderer, 140_000);
        assert_eq!(events(&renderer), vec![0, 24_000, 168_000]);
        let pos = renderer.position_at(30_000).expect("playing");
        assert_eq!(pos.beat, 1);
        assert!(
            (pos.phase - 6_000.0 / 144_000.0).abs() < 1e-4,
            "phase {}",
            pos.phase
        );
    }

    #[test]
    fn meter_shrink_applies_to_the_current_bar() {
        let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
        renderer.play();
        render_chunks(&mut renderer, 30_000);
        renderer.set_project(
            project(vec![Bar::new(Meter::new(2, 4), 120.0)]),
            SequenceEdit::InPlace,
        );
        render_chunks(&mut renderer, 200_000);
        assert_eq!(
            events(&renderer),
            vec![
                0, 24_000, 48_000, 72_000, 96_000, 120_000, 144_000, 168_000, 192_000, 216_000
            ]
        );
    }

    #[test]
    fn meter_shrink_past_the_position_starts_the_next_bar() {
        let bars = vec![
            Bar::new(Meter::new(4, 4), 120.0),
            Bar::new(Meter::new(3, 4), 60.0),
        ];
        let mut renderer = Renderer::new(SR, project(bars));
        renderer.play();
        render_chunks(&mut renderer, 50_000);
        renderer.set_project(
            project(vec![
                Bar::new(Meter::new(2, 4), 120.0),
                Bar::new(Meter::new(3, 4), 60.0),
            ]),
            SequenceEdit::InPlace,
        );
        render_chunks(&mut renderer, 1_000);
        assert_eq!(renderer.events.last(), Some(&(50_000, ClickClass::Strong)));
        assert_eq!(renderer.position_at(50_500).map(|bar| bar.index), Some(1));
    }

    #[test]
    fn meter_grow_applies_to_the_current_bar() {
        let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
        renderer.play();
        render_chunks(&mut renderer, 30_000);
        renderer.set_project(
            project(vec![Bar::new(Meter::new(6, 4), 120.0)]),
            SequenceEdit::InPlace,
        );
        render_chunks(&mut renderer, 70_000);
        let pos = renderer.position_at(100_000).expect("playing");
        assert_eq!((pos.index, pos.beat), (0, 4));
    }

    #[test]
    fn subdivision_change_applies_to_the_current_beat() {
        let mut off = (*project(vec![Bar::new(Meter::new(4, 4), 120.0)])).clone();
        off.subdivision = Subdivision::Off;
        let mut renderer = Renderer::new(SR, Arc::new(off));
        renderer.play();
        render_chunks(&mut renderer, 30_000);
        let mut eighth = (*project(vec![Bar::new(Meter::new(4, 4), 120.0)])).clone();
        eighth.subdivision = Subdivision::Eighth;
        renderer.set_project(Arc::new(eighth), SequenceEdit::InPlace);
        render_chunks(&mut renderer, 70_000);
        assert_eq!(
            events(&renderer),
            vec![0, 24_000, 36_000, 48_000, 60_000, 72_000, 84_000, 96_000]
        );
    }

    #[test]
    fn tempo_change_in_the_last_beat_moves_the_bar_line() {
        let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
        renderer.play();
        render_chunks(&mut renderer, 80_000);
        renderer.set_project(
            project(vec![Bar::new(Meter::new(4, 4), 240.0)]),
            SequenceEdit::InPlace,
        );
        render_chunks(&mut renderer, 30_000);
        assert_eq!(
            events(&renderer),
            vec![0, 24_000, 48_000, 72_000, 84_000, 96_000, 108_000]
        );
    }

    #[test]
    fn repeat_changes_in_the_last_beat_decide_the_bar_line() {
        let next_bar_after = |before: u16, after: u16| {
            let mut first = Bar::new(Meter::new(4, 4), 120.0);
            first.repeats = Repeats::from(before);
            let second = Bar::new(Meter::new(3, 4), 120.0);
            let mut renderer = Renderer::new(SR, project(vec![first.clone(), second.clone()]));
            renderer.play();
            render_chunks(&mut renderer, 80_000);
            first.repeats = Repeats::from(after);
            renderer.set_project(project(vec![first, second]), SequenceEdit::InPlace);
            render_chunks(&mut renderer, 20_000);
            renderer.position_at(100_000).map(|bar| bar.index)
        };
        assert_eq!(next_bar_after(2, 1), Some(1));
        assert_eq!(next_bar_after(1, 2), Some(0));
    }

    #[test]
    fn sequence_edits_keep_the_playing_bar() {
        let bars = || {
            vec![
                Bar::new(Meter::new(4, 4), 120.0),
                Bar::new(Meter::new(3, 4), 90.0),
                Bar::new(Meter::new(2, 4), 60.0),
            ]
        };
        let playing_bar_after = |edit: SequenceEdit| {
            let mut edited = bars();

            match &edit {
                SequenceEdit::Inserted(at) => edited.insert(*at, edited[0].clone()),
                SequenceEdit::Removed(range) => drop(edited.drain(range.clone())),
                SequenceEdit::InPlace => {}
            }

            let mut renderer = Renderer::new(SR, project(bars()));
            renderer.play();
            render_chunks(&mut renderer, 230_000);
            renderer.set_project(project(edited), edit);
            renderer.position_at(230_000).map(|bar| bar.index)
        };
        assert_eq!(playing_bar_after(SequenceEdit::Inserted(1)), Some(3));
        assert_eq!(playing_bar_after(SequenceEdit::Inserted(3)), Some(2));
        assert_eq!(playing_bar_after(SequenceEdit::Removed(0..1)), Some(1));
        assert_eq!(playing_bar_after(SequenceEdit::Removed(1..2)), Some(1));
        assert_eq!(playing_bar_after(SequenceEdit::Removed(2..3)), Some(0));
    }

    #[test]
    fn volume_mutes_and_turns_up_the_click() {
        let render_at = |volume: f32| {
            let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
            renderer.set_volume(volume);
            renderer.play();
            render_chunks(&mut renderer, 2_000)
        };

        assert!(peak(&render_at(0.0)) < 1e-6);
        let quiet = peak(&render_at(0.25));
        let loud = peak(&render_at(1.0));
        assert!(quiet > 0.0);
        assert!(loud > quiet * 1.5, "quiet {quiet} loud {loud}");
    }

    #[test]
    fn stop_lets_the_current_click_ring_out() {
        let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
        renderer.play();
        render_chunks(&mut renderer, 256);
        renderer.stop();
        let tail = render_chunks(&mut renderer, 4_000);
        assert!(peak(&tail[..256]) > 0.01);
        assert!(peak(&tail[3_000..]) < 1e-6);
        assert_eq!(events(&renderer), vec![0]);
    }

    #[test]
    fn phase_follows_the_beat() {
        let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
        renderer.play();
        render_chunks(&mut renderer, 30_000);
        let pos = renderer.position_at(30_000).expect("playing");
        assert_eq!(pos.index, 0);
        assert_eq!(pos.beat, 1);
        assert!((pos.phase - 0.25).abs() < 1e-4, "phase {}", pos.phase);
    }

    #[test]
    fn delayed_position_maps_to_the_previous_bar() {
        let mut renderer = Renderer::new(SR, project(vec![Bar::new(Meter::new(4, 4), 120.0)]));
        renderer.play();
        render_chunks(&mut renderer, 100_000);
        let old = renderer.position_at(95_000).expect("playing");
        assert_eq!(old.index, 0);
        assert_eq!(old.beat, 3);
        assert!((old.phase - (95_000.0 - 72_000.0) / 24_000.0).abs() < 1e-4);
        let now = renderer.position_at(100_000).expect("playing");
        assert_eq!(now.index, 0);
        assert_eq!(now.beat, 0);
    }
}
