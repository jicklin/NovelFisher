use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, env, fs, io, path::PathBuf};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub family: String,
    pub size: u32,
    pub fg: u32,
    pub auto_color: bool,
    pub bg: u32,
    pub opacity: u8,
    pub text_opacity: u8,
    pub topmost: bool,
    pub smart_break: bool,
    pub auto_turn: bool,
    pub speed: u32,
    pub click_through: bool,
    pub snap: bool,
    pub keys: [String; 4],
}

impl Default for Config {
    fn default() -> Self {
        Self {
            family: "Microsoft YaHei UI".into(),
            size: 16,
            fg: 0xdce9e3,
            auto_color: true,
            bg: 0x14231f,
            opacity: 90,
            text_opacity: 100,
            topmost: true,
            smart_break: true,
            auto_turn: false,
            speed: 400,
            click_through: false,
            snap: true,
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

#[derive(Clone, Deserialize, Serialize)]
pub struct Scene {
    family: String,
    size: u32,
    fg: u32,
    #[serde(default)]
    auto_color: Option<bool>,
    bg: u32,
    opacity: u8,
    text_opacity: u8,
    topmost: bool,
    pub rect: Option<[i32; 4]>,
}

impl Scene {
    pub fn capture(config: &Config, rect: Option<[i32; 4]>) -> Self {
        Self {
            family: config.family.clone(),
            size: config.size,
            fg: config.fg,
            auto_color: Some(config.auto_color),
            bg: config.bg,
            opacity: config.opacity,
            text_opacity: config.text_opacity,
            topmost: config.topmost,
            rect,
        }
    }

    pub fn preset(index: usize) -> Self {
        let mut scene = Self::capture(&Config::default(), None);
        scene.auto_color = None;
        match index {
            0 => {
                scene.family = "Consolas".into();
                scene.size = 14;
                scene.fg = 0xbbc8bf;
                scene.opacity = 0;
            }
            1 => {
                scene.size = 15;
                scene.fg = 0xd4d4d4;
                scene.bg = 0x1e1e1e;
                scene.opacity = 90;
            }
            _ => {
                scene.size = 18;
                scene.fg = 0x293832;
                scene.bg = 0xf8f7f2;
                scene.opacity = 100;
            }
        }
        scene
    }

    pub fn apply(&self, config: &mut Config) {
        config.family.clone_from(&self.family);
        config.size = self.size.clamp(10, 64);
        config.fg = self.fg;
        if let Some(enabled) = self.auto_color {
            config.auto_color = enabled;
        }
        config.bg = self.bg;
        config.opacity = self.opacity.min(100);
        config.text_opacity = self.text_opacity.clamp(10, 100);
        config.topmost = self.topmost;
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub config: Config,
    pub last: Option<PathBuf>,
    pub positions: BTreeMap<PathBuf, usize>,
    pub bounds: Option<[f32; 4]>,
    pub scenes: [Option<Scene>; 3],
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
        value.config.speed = value.config.speed.clamp(100, 1200);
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
