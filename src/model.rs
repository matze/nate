use serde::{Deserialize, Serialize};
use std::num::NonZeroU8;
use std::path::{Path, PathBuf};

pub const MIN_BPM: f64 = 20.0;
pub const MAX_BPM: f64 = 300.0;
pub const MAX_BEATS: u8 = 16;
/// Loudness of a new project, as a share of the maximum.
pub const DEFAULT_VOLUME: f32 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meter {
    pub beats: u8,
    pub unit: u8,
}

impl Default for Meter {
    fn default() -> Self {
        Self { beats: 4, unit: 4 }
    }
}

impl Meter {
    pub const UNITS: [u8; 4] = [2, 4, 8, 16];

    pub fn new(beats: u8, unit: u8) -> Self {
        let mut m = Self { beats, unit };
        m.sanitize();
        m
    }

    pub fn sanitize(&mut self) {
        self.beats = self.beats.clamp(1, MAX_BEATS);
        if !Self::UNITS.contains(&self.unit) {
            self.unit = 4;
        }
    }

    pub fn label(&self) -> String {
        format!("{}/{}", self.beats, self.unit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Accent {
    Strong,
    Normal,
    Muted,
}

impl Accent {
    pub fn cycle(self) -> Self {
        match self {
            Self::Strong => Self::Normal,
            Self::Normal => Self::Muted,
            Self::Muted => Self::Strong,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Strong => "strong",
            Self::Normal => "normal",
            Self::Muted => "muted",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Subdivision {
    #[default]
    Off,
    Eighth,
    Triplet,
    Sixteenth,
}

impl Subdivision {
    pub const ALL: [Subdivision; 4] = [
        Subdivision::Off,
        Subdivision::Eighth,
        Subdivision::Triplet,
        Subdivision::Sixteenth,
    ];

    pub fn divisions(self) -> u32 {
        match self {
            Self::Off => 1,
            Self::Eighth => 2,
            Self::Triplet => 3,
            Self::Sixteenth => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "None",
            Self::Eighth => "8ths",
            Self::Triplet => "Triplets",
            Self::Sixteenth => "16ths",
        }
    }
}

/// How many times a bar plays before the sequence advances, 1 to `MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u16", into = "u16")]
pub struct Repeats(NonZeroU8);

impl Repeats {
    pub const ONE: Self = Self(NonZeroU8::MIN);
    pub const MAX: u8 = 99;

    pub fn count(self) -> u32 {
        u32::from(self.0.get())
    }

    /// The count `steps` away, kept within 1 to `MAX`.
    pub fn step(self, steps: i32) -> Self {
        Self::clamped(i32::from(self.0.get()) + steps)
    }

    fn is_one(&self) -> bool {
        *self == Self::ONE
    }

    fn clamped(count: i32) -> Self {
        let count = count.clamp(1, i32::from(Self::MAX)) as u8;
        Self(NonZeroU8::new(count).unwrap_or(NonZeroU8::MIN))
    }
}

impl Default for Repeats {
    fn default() -> Self {
        Self::ONE
    }
}

/// Clamps, so a session file with a count out of range still loads.
impl From<u16> for Repeats {
    fn from(count: u16) -> Self {
        Self::clamped(i32::from(count))
    }
}

impl From<Repeats> for u16 {
    fn from(repeats: Repeats) -> Self {
        u16::from(repeats.0.get())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Bar {
    pub meter: Meter,
    pub bpm: f64,
    pub accents: Vec<Accent>,
    #[serde(default, skip_serializing_if = "Repeats::is_one")]
    pub repeats: Repeats,
}

impl Bar {
    pub fn new(meter: Meter, bpm: f64) -> Self {
        let mut bar = Self {
            meter,
            bpm,
            accents: Vec::new(),
            repeats: Repeats::ONE,
        };
        bar.sanitize();
        bar
    }

    pub fn sanitize(&mut self) {
        if !self.bpm.is_finite() {
            self.bpm = 120.0;
        }

        self.bpm = self.bpm.clamp(MIN_BPM, MAX_BPM);
        self.set_meter(self.meter);
    }

    pub fn set_meter(&mut self, meter: Meter) {
        let old = std::mem::take(&mut self.accents);
        self.meter = meter;
        self.meter.sanitize();
        let beats = self.meter.beats as usize;
        self.accents = (0..beats)
            .map(|i| {
                old.get(i).copied().unwrap_or(if i == 0 {
                    Accent::Strong
                } else {
                    Accent::Normal
                })
            })
            .collect();
    }
}

#[derive(Clone, Debug)]
pub struct Project {
    pub bars: Vec<Bar>,
    pub subdivision: Subdivision,
    pub device: String,
    /// Master loudness from 0.0 to 1.0.
    pub volume: f32,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            bars: vec![Bar::new(Meter::default(), 120.0)],
            subdivision: Subdivision::Off,
            device: "default".into(),
            volume: DEFAULT_VOLUME,
        }
    }
}

impl Project {
    pub fn sanitize(&mut self) {
        if self.bars.is_empty() {
            self.bars.push(Bar::new(Meter::default(), 120.0));
        }
        for bar in &mut self.bars {
            bar.sanitize();
        }
        if self.device.trim().is_empty() {
            self.device = "default".into();
        }
        if !self.volume.is_finite() {
            self.volume = DEFAULT_VOLUME;
        }
        self.volume = self.volume.clamp(0.0, 1.0);
    }

    pub fn load(paths: &Paths) -> Self {
        let mut project = Self::default();
        if let Some(config) = read_json::<ConfigFile>(&paths.config) {
            project.device = config.device;
            project.volume = config.volume;
        }
        if let Some(session) = read_json::<SessionFile>(&paths.session) {
            project.bars = session.bars;
            project.subdivision = session.subdivision;
        }
        project.sanitize();
        project
    }

    pub fn save(&self, paths: &Paths) -> std::io::Result<()> {
        write_json(
            &paths.session,
            &SessionFile {
                bars: self.bars.clone(),
                subdivision: self.subdivision,
            },
        )?;
        write_json(
            &paths.config,
            &ConfigFile {
                device: self.device.clone(),
                volume: self.volume,
            },
        )
    }
}

#[derive(Clone, Debug)]
pub struct Paths {
    pub config: PathBuf,
    pub session: PathBuf,
}

impl Paths {
    pub fn resolve() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let config_home = absolute_env("XDG_CONFIG_HOME")
            .or_else(|| home.as_ref().map(|home| home.join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));
        let state_home = absolute_env("XDG_STATE_HOME")
            .or_else(|| home.as_ref().map(|home| home.join(".local/state")))
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            config: config_home.join("nate").join("config.json"),
            session: state_home.join("nate").join("session.json"),
        }
    }
}

fn absolute_env(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

#[derive(Serialize, Deserialize)]
struct SessionFile {
    bars: Vec<Bar>,
    subdivision: Subdivision,
}

#[derive(Serialize, Deserialize)]
struct ConfigFile {
    device: String,
    #[serde(default = "default_volume")]
    volume: f32,
}

fn default_volume() -> f32 {
    DEFAULT_VOLUME
}

/// Reads `path` as JSON. A file that exists but does not parse is moved aside
/// to `<name>.invalid`, so the next save cannot overwrite it.
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text)
        .inspect_err(|_| {
            let _ = std::fs::rename(path, sibling(path, "invalid"));
        })
        .ok()
}

/// Writes through a temporary file and a rename, so a crash mid-write leaves
/// the previous file intact.
fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }

    let text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    let temporary = sibling(path, "tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempTree {
        paths: Paths,
        root: PathBuf,
    }

    impl TempTree {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "nate-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let config_dir = root.join("config").join("nate");
            let state_dir = root.join("state").join("nate");
            Self {
                paths: Paths {
                    config: config_dir.join("config.json"),
                    session: state_dir.join("session.json"),
                },
                root,
            }
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn sample_project() -> Project {
        let mut first = Bar::new(Meter::new(3, 4), 90.0);
        first.accents[1] = Accent::Muted;
        Project {
            bars: vec![first, Bar::new(Meter::new(7, 8), 140.0)],
            subdivision: Subdivision::Triplet,
            device: "null".into(),
            volume: 0.35,
        }
    }

    fn read<T: serde::de::DeserializeOwned>(path: &Path) -> T {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn saves_state_and_preference_separately() {
        let tree = TempTree::new();
        sample_project().save(&tree.paths).unwrap();

        let session: serde_json::Value = read(&tree.paths.session);
        let config: serde_json::Value = read(&tree.paths.config);

        assert!(session.get("device").is_none());
        assert_eq!(session["subdivision"], "Triplet");
        assert_eq!(session["bars"][0]["meter"]["beats"], 3);
        assert_eq!(config["device"], "null");
        assert_eq!(config["volume"], 0.35);
        assert!(config.get("bars").is_none());
    }

    #[test]
    fn loads_split_files() {
        let tree = TempTree::new();
        sample_project().save(&tree.paths).unwrap();

        let loaded = Project::load(&tree.paths);

        assert_eq!(loaded.device, "null");
        assert_eq!(loaded.volume, 0.35);
        assert_eq!(loaded.subdivision, Subdivision::Triplet);
        assert_eq!(loaded.bars.len(), 2);
        assert_eq!(loaded.bars[0].meter, Meter::new(3, 4));
        assert_eq!(loaded.bars[0].accents[1], Accent::Muted);
        assert_eq!(loaded.bars[1].meter, Meter::new(7, 8));
    }

    #[test]
    fn config_without_a_volume_loads_the_default() {
        let tree = TempTree::new();
        std::fs::create_dir_all(tree.paths.config.parent().unwrap()).unwrap();
        std::fs::write(&tree.paths.config, r#"{"device":"null"}"#).unwrap();

        let loaded = Project::load(&tree.paths);

        assert_eq!(loaded.device, "null");
        assert_eq!(loaded.volume, DEFAULT_VOLUME);
    }

    #[test]
    fn volume_is_clamped_and_nan_falls_back() {
        let mut project = Project {
            volume: 2.0,
            ..Project::default()
        };
        project.sanitize();
        assert_eq!(project.volume, 1.0);

        project.volume = -0.5;
        project.sanitize();
        assert_eq!(project.volume, 0.0);

        project.volume = f32::NAN;
        project.sanitize();
        assert_eq!(project.volume, DEFAULT_VOLUME);
    }

    #[test]
    fn invalid_session_is_kept_aside_and_not_overwritten() {
        let tree = TempTree::new();
        sample_project().save(&tree.paths).unwrap();
        std::fs::write(&tree.paths.session, "{ truncated").unwrap();

        let loaded = Project::load(&tree.paths);
        loaded.save(&tree.paths).unwrap();

        assert_eq!(loaded.bars.len(), 1);
        let kept = sibling(&tree.paths.session, "invalid");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "{ truncated");
    }

    #[test]
    fn repeats_default_to_one_and_clamp() {
        let loaded_repeats = |repeats_field: &str| {
            serde_json::from_str::<Bar>(&format!(
                r#"{{"meter":{{"beats":4,"unit":4}},"bpm":120,"accents":["Strong","Normal","Normal","Normal"]{repeats_field}}}"#
            ))
            .unwrap()
            .repeats
        };
        assert_eq!(loaded_repeats(""), Repeats::ONE);
        assert_eq!(loaded_repeats(r#","repeats":0"#), Repeats::ONE);
        assert_eq!(loaded_repeats(r#","repeats":65535"#).count(), 99);
        assert_eq!(Repeats::ONE.step(-3), Repeats::ONE);
        assert_eq!(Repeats::ONE.step(200).count(), 99);

        let mut bar = Bar::new(Meter::new(4, 4), 120.0);
        assert!(serde_json::to_value(&bar).unwrap().get("repeats").is_none());
        bar.repeats = Repeats::from(4);
        let value = serde_json::to_value(&bar).unwrap();
        assert_eq!(value["repeats"], 4);
    }

    #[test]
    fn sanitize_fills_and_truncates_accents() {
        let mut bar = Bar::new(Meter::new(3, 4), 90.0);
        bar.accents = vec![Accent::Muted; 5];
        bar.sanitize();
        assert_eq!(bar.accents, vec![Accent::Muted; 3]);

        bar.accents.clear();
        bar.sanitize();
        assert_eq!(
            bar.accents,
            vec![Accent::Strong, Accent::Normal, Accent::Normal]
        );
    }
}
