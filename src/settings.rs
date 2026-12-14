use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, env, fs, io, path::PathBuf};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub family: String,
    pub size: u32,
    pub fg: u32,
    pub bg: u32,
    pub opacity: u8,
    pub text_opacity: u8,
    pub topmost: bool,
    pub keys: [String; 4],
}

impl Default for Config {
    fn default() -> Self {
        Self {
            family: "Microsoft YaHei UI".into(),
            size: 16,
            fg: 0xdce9e3,
            bg: 0x14231f,
            opacity: 90,
            text_opacity: 100,
            topmost: true,
            keys: [
                "Ctrl+Alt+Left",
                "Ctrl+Alt+Right",
                "Ctrl+Alt+H",
                "Ctrl+Alt+O",
            ]
            .map(String::from),
        }
    }
}

impl Config {
    pub fn line_height(&self) -> f32 {
        (self.size as f32 * 1.5).ceil()
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub config: Config,
    pub last: Option<PathBuf>,
    pub positions: BTreeMap<PathBuf, usize>,
    pub bounds: Option<[f32; 4]>,
}

impl Settings {
    fn path() -> PathBuf {
        if cfg!(test) {
            return PathBuf::from("target/window-test/settings.json");
        }
        PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
            .join("NovelFisher")
            .join("settings.json")
    }

    pub fn load() -> Self {
        let mut value: Self = fs::read(Self::path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        value.config.size = value.config.size.clamp(10, 64);
        value.config.opacity = value.config.opacity.min(100);
        value.config.text_opacity = value.config.text_opacity.clamp(10, 100);
        value
    }

    pub fn save(&self) -> io::Result<()> {
        let path = Self::path();
        fs::create_dir_all(path.parent().unwrap())?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temp, path)
    }
}
