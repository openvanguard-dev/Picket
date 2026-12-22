//! Appearance settings, shared by the popover and the companion window.
//!
//! They live on the Rust side because they configure windows (style, size, corner,
//! background, capture protection). Stored as JSON at `$PICKET_HOME/app-settings.json`
//! with owner-only permissions; a missing or unreadable file means defaults.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Classic = menu-bar popover only; Companion = also Pip on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    #[default]
    Classic,
    Companion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Animation {
    #[default]
    Lively,
    Calm,
    Still,
}

/// How often Companion Pip speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Talk {
    /// Only when a session needs the user.
    #[default]
    Quiet,
    /// Also finished tasks and greetings.
    Chatty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PipSize {
    S,
    #[default]
    M,
    L,
}

impl PipSize {
    /// Pip's drawn size in points.
    pub fn points(self) -> f64 {
        match self {
            PipSize::S => 96.0,
            PipSize::M => 128.0,
            PipSize::L => 168.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

/// What Pip shows about running subagents and token usage (read-only insight).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum UsageDisplay {
    #[default]
    Both,
    Tokens,
    Agents,
    Off,
}

/// Who Pip is: the meerkat (dressed by a skin) or an anime character (coloured by a theme).
pub const CHARACTERS: [&str; 7] = [
    "meerkat",
    "pip-f",
    "pip-m",
    "vanguard-m",
    "vanguard-f",
    "action-m",
    "action-f",
];
/// The meerkat's outfits.
pub const SKINS: [&str; 6] = [
    "nightwatch",
    "scout",
    "nightowl",
    "tinkerer",
    "frost",
    "vanguard",
];
/// The anime characters' colour themes.
pub const THEMES: [&str; 3] = ["nightwatch", "frost", "ranger"];
pub const MIN_OPACITY: u8 = 60;
pub const MAX_OPACITY: u8 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub style: Style,
    pub character: String,
    pub skin: String,
    pub theme: String,
    pub animation: Animation,
    pub talk: Talk,
    pub size: PipSize,
    pub corner: Corner,
    /// Background opacity of the popover and speech bubbles, in percent (60–100).
    pub opacity: u8,
    /// Native blur behind the popover.
    pub frosted: bool,
    /// Keep Picket's windows out of screen sharing and screenshots.
    pub hide_from_capture: bool,
    pub sounds: bool,
    /// Subagents and token usage on Pip and in the sessions list.
    pub usage: UsageDisplay,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            style: Style::Classic,
            character: CHARACTERS[0].into(),
            skin: SKINS[0].into(),
            theme: THEMES[0].into(),
            animation: Animation::Lively,
            talk: Talk::Quiet,
            size: PipSize::M,
            corner: Corner::BottomRight,
            opacity: 85,
            frosted: true,
            hide_from_capture: true,
            sounds: false,
            usage: UsageDisplay::Both,
        }
    }
}

impl Settings {
    /// Brings out-of-range values back into range (hand-edited or older files).
    pub fn normalized(mut self) -> Self {
        self.opacity = self.opacity.clamp(MIN_OPACITY, MAX_OPACITY);
        if !CHARACTERS.contains(&self.character.as_str()) {
            self.character = CHARACTERS[0].into();
        }
        if !SKINS.contains(&self.skin.as_str()) {
            self.skin = SKINS[0].into();
        }
        if !THEMES.contains(&self.theme.as_str()) {
            self.theme = THEMES[0].into();
        }
        self
    }
}

pub fn default_path() -> PathBuf {
    picket_ipc::picket_home().join("app-settings.json")
}

/// Reads settings, falling back to defaults for a missing or unreadable file and for
/// any field that is missing or invalid.
pub fn load(path: &Path) -> Settings {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Settings::default();
    };
    // Tolerate unknown enum values field by field: start from defaults and overlay
    // every field that parses on its own.
    let Ok(serde_json::Value::Object(saved)) = serde_json::from_str::<serde_json::Value>(&text)
    else {
        return Settings::default();
    };
    let mut merged = serde_json::to_value(Settings::default()).expect("settings serialize");
    if let serde_json::Value::Object(map) = &mut merged {
        for (key, value) in saved {
            if let Some(slot) = map.get_mut(&key) {
                let previous = std::mem::replace(slot, value);
                if serde_json::from_value::<Settings>(serde_json::Value::Object(map.clone()))
                    .is_err()
                {
                    map.insert(key, previous);
                }
            }
        }
    }
    serde_json::from_value::<Settings>(merged)
        .unwrap_or_default()
        .normalized()
}

/// Writes settings atomically with owner-only permissions.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(settings).expect("settings serialize") + "\n";
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        use std::io::Write;
        options.open(&tmp)?.write_all(text.as_bytes())?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pk-settings-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("app-settings.json")
    }

    #[test]
    fn missing_or_broken_files_give_defaults() {
        let path = temp("missing");
        assert_eq!(load(&path), Settings::default());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(load(&path), Settings::default());
    }

    #[test]
    fn round_trips_with_private_permissions() {
        let path = temp("roundtrip");
        let s = Settings {
            style: Style::Companion,
            character: "action-f".into(),
            skin: "vanguard".into(),
            theme: "ranger".into(),
            animation: Animation::Calm,
            talk: Talk::Chatty,
            size: PipSize::L,
            corner: Corner::TopLeft,
            opacity: 70,
            frosted: false,
            hide_from_capture: false,
            sounds: true,
            usage: UsageDisplay::Agents,
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("\"hideFromCapture\": false")
        );
    }

    #[test]
    fn invalid_fields_fall_back_one_by_one() {
        let path = temp("partial");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r#"{"style":"companion","corner":"middle","opacity":20,"skin":"pirate","character":"robot","theme":"neon","sounds":true,"future":1}"#,
        )
        .unwrap();
        let s = load(&path);
        assert_eq!(s.style, Style::Companion);
        assert_eq!(s.corner, Corner::BottomRight);
        assert_eq!(s.opacity, MIN_OPACITY);
        assert_eq!(s.skin, "nightwatch");
        assert_eq!(s.character, "meerkat");
        assert_eq!(s.theme, "nightwatch");
        assert!(s.sounds);
    }

    #[test]
    fn older_files_keep_their_skin_and_get_the_meerkat() {
        let path = temp("older");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"style":"classic","skin":"scout"}"#).unwrap();
        let s = load(&path);
        assert_eq!(s.skin, "scout");
        assert_eq!(s.character, "meerkat");
        assert_eq!(s.theme, "nightwatch");
    }
}
