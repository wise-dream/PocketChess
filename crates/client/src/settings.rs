//! Persistent client settings (JSON in the platform config directory).

use crate::i18n::Lang;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePref {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewMode {
    Full,
    Compact,
    Mini,
}

impl ViewMode {
    pub fn next(self) -> ViewMode {
        match self {
            ViewMode::Full => ViewMode::Compact,
            ViewMode::Compact => ViewMode::Mini,
            ViewMode::Mini => ViewMode::Full,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoardTheme {
    Walnut,
    Forest,
    Ocean,
    Slate,
}

impl BoardTheme {
    pub const ALL: [BoardTheme; 4] = [
        BoardTheme::Walnut,
        BoardTheme::Forest,
        BoardTheme::Ocean,
        BoardTheme::Slate,
    ];
}

/// Actions that can be bound to keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HotkeyAction {
    ModeFull,
    ModeCompact,
    ModeMini,
    CycleMode,
    AlwaysOnTop,
    FlipBoard,
    PrevMove,
    NextMove,
    FirstMove,
    LastMove,
    Back,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 11] = [
        HotkeyAction::CycleMode,
        HotkeyAction::ModeFull,
        HotkeyAction::ModeCompact,
        HotkeyAction::ModeMini,
        HotkeyAction::AlwaysOnTop,
        HotkeyAction::FlipBoard,
        HotkeyAction::PrevMove,
        HotkeyAction::NextMove,
        HotkeyAction::FirstMove,
        HotkeyAction::LastMove,
        HotkeyAction::Back,
    ];
}

/// A key with modifiers. `key` is an [`egui::Key`] name (e.g. "M", "ArrowLeft").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyBinding {
    pub key: String,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
}

impl KeyBinding {
    pub fn new(key: &str, ctrl: bool, shift: bool, alt: bool) -> Self {
        KeyBinding {
            key: key.to_string(),
            ctrl,
            shift,
            alt,
        }
    }
    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str(if cfg!(target_os = "macos") {
                "⌘ "
            } else {
                "Ctrl+"
            });
        }
        if self.alt {
            s.push_str(if cfg!(target_os = "macos") {
                "⌥ "
            } else {
                "Alt+"
            });
        }
        if self.shift {
            s.push_str("Shift+");
        }
        let k = match self.key.as_str() {
            "ArrowLeft" => "←",
            "ArrowRight" => "→",
            "ArrowUp" => "↑",
            "ArrowDown" => "↓",
            "Escape" => "Esc",
            k => k,
        };
        s.push_str(k);
        s
    }
}

pub fn default_hotkeys() -> BTreeMap<HotkeyAction, KeyBinding> {
    use HotkeyAction::*;
    BTreeMap::from([
        (CycleMode, KeyBinding::new("M", true, false, false)),
        (ModeFull, KeyBinding::new("1", true, false, false)),
        (ModeCompact, KeyBinding::new("2", true, false, false)),
        (ModeMini, KeyBinding::new("3", true, false, false)),
        (AlwaysOnTop, KeyBinding::new("T", true, false, false)),
        (FlipBoard, KeyBinding::new("F", true, false, false)),
        (PrevMove, KeyBinding::new("ArrowLeft", false, false, false)),
        (NextMove, KeyBinding::new("ArrowRight", false, false, false)),
        (FirstMove, KeyBinding::new("ArrowUp", false, false, false)),
        (LastMove, KeyBinding::new("ArrowDown", false, false, false)),
        (Back, KeyBinding::new("Escape", false, false, false)),
    ])
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModeSizes {
    pub full: [f32; 2],
    pub compact: [f32; 2],
    pub mini: [f32; 2],
}

impl Default for ModeSizes {
    fn default() -> Self {
        ModeSizes {
            full: [1120.0, 740.0],
            compact: [400.0, 500.0],
            mini: [300.0, 330.0],
        }
    }
}

impl ModeSizes {
    pub fn get(&self, m: ViewMode) -> [f32; 2] {
        match m {
            ViewMode::Full => self.full,
            ViewMode::Compact => self.compact,
            ViewMode::Mini => self.mini,
        }
    }
    pub fn set(&mut self, m: ViewMode, s: [f32; 2]) {
        match m {
            ViewMode::Full => self.full = s,
            ViewMode::Compact => self.compact = s,
            ViewMode::Mini => self.mini = s,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub server_url: String,
    pub name: String,
    /// Secret account key. Stored locally with owner-only permissions.
    pub account_key: Option<String>,
    pub language: Lang,
    pub theme: ThemePref,
    pub board_theme: BoardTheme,
    pub show_coords: bool,
    pub show_legal: bool,
    pub show_last_move: bool,
    pub animations: bool,
    pub sound: bool,
    pub volume: f32,
    pub notifications: bool,
    pub do_not_disturb: bool,
    pub flash_taskbar: bool,
    pub confirm_resign: bool,
    /// Moves made during the opponent's turn are queued and played automatically.
    pub premoves: bool,
    pub view_mode: ViewMode,
    pub always_on_top: bool,
    pub close_to_tray: bool,
    pub sizes: ModeSizes,
    pub hotkeys: BTreeMap<HotkeyAction, KeyBinding>,
    /// Game ids whose board the user flipped.
    pub flipped: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            server_url: "ws://127.0.0.1:7878/ws".into(),
            name: String::new(),
            account_key: None,
            language: Lang::detect(),
            theme: ThemePref::System,
            board_theme: BoardTheme::Walnut,
            show_coords: true,
            show_legal: true,
            show_last_move: true,
            animations: true,
            sound: true,
            volume: 0.6,
            notifications: true,
            do_not_disturb: false,
            flash_taskbar: true,
            confirm_resign: true,
            premoves: true,
            view_mode: ViewMode::Full,
            always_on_top: false,
            close_to_tray: false,
            sizes: ModeSizes::default(),
            hotkeys: default_hotkeys(),
            flipped: Vec::new(),
        }
    }
}

pub fn config_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("POCKET_CHESS_CONFIG_DIR") {
        return Some(PathBuf::from(p));
    }
    directories::ProjectDirs::from("org", "PocketChess", "PocketChess")
        .map(|d| d.config_dir().to_path_buf())
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        config_dir().map(|d| d.join("settings.json"))
    }

    pub fn load() -> Settings {
        let Some(path) = Self::path() else {
            return Settings::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(s) => match serde_json::from_str::<Settings>(&s) {
                Ok(mut st) => {
                    // New actions added in later versions get their defaults.
                    for (a, k) in default_hotkeys() {
                        st.hotkeys.entry(a).or_insert(k);
                    }
                    st
                }
                Err(e) => {
                    tracing::warn!("settings file is invalid ({e}); using defaults");
                    let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        }
    }

    /// Writes atomically (temp file + rename) with owner-only permissions.
    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("json.tmp");
        let data = match serde_json::to_vec_pretty(self) {
            Ok(d) => d,
            Err(e) => {
                tracing::error!("serialize settings: {e}");
                return;
            }
        };
        let write = || -> std::io::Result<()> {
            use std::io::Write;
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts.open(&tmp)?;
            f.write_all(&data)?;
            f.sync_all()?;
            std::fs::rename(&tmp, &path)?;
            Ok(())
        };
        if let Err(e) = write() {
            tracing::error!("save settings: {e}");
        }
    }

    pub fn is_flipped(&self, game: &str) -> bool {
        self.flipped.iter().any(|g| g == game)
    }

    pub fn toggle_flip(&mut self, game: &str) {
        if let Some(i) = self.flipped.iter().position(|g| g == game) {
            self.flipped.remove(i);
        } else {
            self.flipped.push(game.to_string());
            if self.flipped.len() > 200 {
                self.flipped.remove(0);
            }
        }
    }
}

/// Turns user input like `chess.example.com`, `https://host`, `localhost:7878`
/// into a WebSocket URL ending in `/ws`.
pub fn normalize_server_url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return None;
    }
    let (scheme, rest) = if let Some(r) = s.strip_prefix("wss://") {
        ("wss", r)
    } else if let Some(r) = s.strip_prefix("ws://") {
        ("ws", r)
    } else if let Some(r) = s.strip_prefix("https://") {
        ("wss", r)
    } else if let Some(r) = s.strip_prefix("http://") {
        ("ws", r)
    } else {
        let host = s.split(['/', ':']).next().unwrap_or("");
        let local = host == "localhost"
            || host.parse::<std::net::IpAddr>().is_ok_and(|ip| match ip {
                std::net::IpAddr::V4(v4) => {
                    v4.is_private() || v4.is_loopback() || v4.is_link_local()
                }
                std::net::IpAddr::V6(v6) => v6.is_loopback(),
            })
            || host.ends_with(".local")
            || host.ends_with(".lan");
        (if local { "ws" } else { "wss" }, s)
    };
    let rest = rest.trim_end_matches('/');
    if rest.is_empty() {
        return None;
    }
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if host.is_empty() {
        return None;
    }
    let path = if path.is_empty() || path == "/" {
        "/ws".to_string()
    } else {
        path.to_string()
    };
    Some(format!("{scheme}://{host}{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_url_normalization() {
        assert_eq!(
            normalize_server_url("chess.example.com").unwrap(),
            "wss://chess.example.com/ws"
        );
        assert_eq!(
            normalize_server_url("https://chess.example.com/").unwrap(),
            "wss://chess.example.com/ws"
        );
        assert_eq!(
            normalize_server_url("localhost:7878").unwrap(),
            "ws://localhost:7878/ws"
        );
        assert_eq!(
            normalize_server_url("192.168.1.5:7878").unwrap(),
            "ws://192.168.1.5:7878/ws"
        );
        assert_eq!(
            normalize_server_url("ws://10.0.0.2:7878/ws").unwrap(),
            "ws://10.0.0.2:7878/ws"
        );
        assert_eq!(
            normalize_server_url("wss://x.org/custom").unwrap(),
            "wss://x.org/custom"
        );
        assert!(normalize_server_url("").is_none());
        assert!(normalize_server_url("a b").is_none());
    }

    #[test]
    fn settings_roundtrip_and_defaults() {
        let s = Settings::default();
        let j = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&j).unwrap();
        assert_eq!(back, s);
        // Missing fields fall back to defaults.
        let partial: Settings = serde_json::from_str(r#"{"name":"Ann"}"#).unwrap();
        assert_eq!(partial.name, "Ann");
        assert!(partial.show_coords);
    }

    #[test]
    fn flip_memory() {
        let mut s = Settings::default();
        s.toggle_flip("g1");
        assert!(s.is_flipped("g1"));
        s.toggle_flip("g1");
        assert!(!s.is_flipped("g1"));
    }
}
