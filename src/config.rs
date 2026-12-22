use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::relay::SCHEMES;
use crate::theme::{Theme, ThemeConfig};
use crate::tls::parse_fingerprint;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub url: Option<String>,
    pub password_command: Option<String>,
    // The SHA-256 fingerprint of the only certificate that the relay can have.
    pub tls_fingerprint: Option<String>,
    pub theme: Option<ThemeConfig>,
    #[serde(default)]
    pub ui: UiConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MsgStyle {
    // A header row with an avatar, the nick and the time, then the text, as in Slack.
    Slack,
    // The nick at the left of a rail in its color.
    Rail,
    // The time and the prefix in a gutter, as in WeeChat.
    Classic,
}

impl MsgStyle {
    pub const ALL: [MsgStyle; 3] = [MsgStyle::Slack, MsgStyle::Rail, MsgStyle::Classic];

    pub fn name(self) -> &'static str {
        match self {
            MsgStyle::Slack => "slack",
            MsgStyle::Rail => "rail",
            MsgStyle::Classic => "classic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Air {
    Off,
    Pause,
    Speaker,
}

impl Air {
    pub const ALL: [Air; 3] = [Air::Off, Air::Pause, Air::Speaker];

    pub fn name(self) -> &'static str {
        match self {
            Air::Off => "off",
            Air::Pause => "pause",
            Air::Speaker => "speaker",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageSize {
    Small,
    Medium,
    Large,
}

impl ImageSize {
    pub const ALL: [ImageSize; 3] = [ImageSize::Small, ImageSize::Medium, ImageSize::Large];

    pub fn name(self) -> &'static str {
        match self {
            ImageSize::Small => "small",
            ImageSize::Medium => "medium",
            ImageSize::Large => "large",
        }
    }

    // The cells of an image in the chat, and the pixels that its thumbnail keeps.
    pub fn cols(self) -> u16 {
        [24, 40, 64][self as usize]
    }

    pub fn rows(self) -> usize {
        [6, 12, 20][self as usize]
    }

    pub fn side(self) -> u32 {
        [160, 320, 512][self as usize]
    }
}

// The panels of the sidebar, in this order.
pub const PANELS: [&str; 5] = ["images", "links", "mentions", "nicks", "stats"];

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    pub minimal: bool,
    pub buffer_list: bool,
    pub side_panels: bool,
    pub stats: bool,
    pub timestamps: bool,
    pub joins_parts: bool,
    pub style: MsgStyle,
    // A link with an image preview shows only the image.
    pub hide_image_urls: bool,
    pub image_size: ImageSize,
    // The images in a row of the images panel.
    pub grid_cols: u16,
    // Short animations (tachyonfx): a new line fades in, popups sweep in, F8 fades the theme.
    pub effects: bool,
    // Nerd Font icons, else plain glyphs.
    pub nerd_icons: bool,
    // The channel name before the input on a chip.
    pub input_chip: bool,
    // The mentions panel lists only the mentions of the open buffer.
    pub mentions_here: bool,
    // A desktop notification for a private message or a mention (OSC 777).
    pub notify: bool,
    pub notify_private: bool,
    pub notify_mentions: bool,
    // Tell others when you type (IRCv3 typing notices).
    pub send_typing: bool,
    // The pulse of a mention on the screen. It needs effects.
    pub mention_glow: bool,
    // Download previews of the links that others post.
    pub previews: bool,
    // The cards of video sites and video files, made with yt-dlp and ffmpeg.
    pub preview_videos: bool,
    // The cells of the nick column in the classic and rail styles, 3 to 20: with the sidebar,
    // and without it.
    pub nick_width: u16,
    pub nick_width_full: u16,
    // An empty row between speakers: off, after a pause of 3 minutes, or at each change.
    pub air: Air,
    // The panels of the sidebar, top to bottom.
    pub panels: Vec<String>,
    // The width of the channel list, and of the sidebar (0: 30 percent of the window).
    pub list_width: u16,
    pub side_width: u16,
    // The height of each sidebar panel, as a share of the sidebar.
    pub panel_sizes: std::collections::BTreeMap<String, u16>,
    pub theme: Option<String>,
    // The name and the icon in the header.
    pub app_name: String,
    pub app_icon: String,
    pub hidden_buffers: Vec<String>,
    pub ignored_nicks: Vec<String>,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            minimal: true,
            buffer_list: true,
            side_panels: true,
            stats: true,
            timestamps: true,
            joins_parts: true,
            style: MsgStyle::Slack,
            hide_image_urls: true,
            image_size: ImageSize::Medium,
            grid_cols: 3,
            effects: true,
            nerd_icons: true,
            input_chip: false,
            mentions_here: false,
            notify: true,
            notify_private: true,
            notify_mentions: true,
            send_typing: false,
            mention_glow: true,
            previews: true,
            preview_videos: true,
            nick_width: 12,
            nick_width_full: 12,
            air: Air::Pause,
            panels: PANELS.iter().map(|p| p.to_string()).collect(),
            list_width: 26,
            side_width: 0,
            panel_sizes: Default::default(),
            theme: None,
            app_name: "tjattis".to_string(),
            app_icon: "♥".to_string(),
            hidden_buffers: Vec::new(),
            ignored_nicks: Vec::new(),
        }
    }
}

pub struct Settings {
    pub url: String,
    pub password: String,
    pub pin: Option<String>,
    pub theme: Option<Theme>,
    pub ui: UiConfig,
    pub path: PathBuf,
}

// The time of the last read line of each buffer, kept between runs.
pub fn marks_path() -> PathBuf {
    if cfg!(test) {
        return env::temp_dir().join(format!("tjattui-test-{}.json", std::process::id()));
    }
    let base = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".local/state")
        });
    base.join("tjattui").join("marks.json")
}

pub fn load_marks(path: &Path) -> std::collections::HashMap<String, i64> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_marks(path: &Path, marks: &std::collections::HashMap<String, i64>) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    write(path, &serde_json::to_string(marks)?)
}

// A new file and a rename, so a crash does not leave half a file. A symlink or a read-only file
// gets a direct write, so the link stays and the write still fails.
fn write(path: &Path, text: &str) -> Result<()> {
    let meta = fs::symlink_metadata(path).ok();
    if meta
        .as_ref()
        .is_some_and(|m| m.file_type().is_symlink() || m.permissions().readonly())
    {
        return Ok(fs::write(path, text)?);
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, text)?;
    if let Some(m) = meta {
        fs::set_permissions(&tmp, m.permissions())?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn path() -> PathBuf {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("tjattui").join("config.toml")
}

// No file and not both overrides: a new user, who gets the setup.
pub fn needs_setup() -> bool {
    !path().exists()
        && (env::var_os("TJATTUI_URL").is_none() || env::var_os("TJATTUI_PASSWORD").is_none())
}

pub fn load() -> Result<Settings> {
    let path = path();
    let cfg: Config = match fs::read_to_string(&path) {
        Ok(s) => toml::from_str(&s).with_context(|| format!("parse {}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    let theme = cfg
        .theme
        .map(Theme::from_config)
        .transpose()
        .with_context(|| format!("[theme] in {}", path.display()))?;
    // The fingerprint belongs to the relay of the file, not to the one of TJATTUI_URL.
    let (url, pin) = match env::var("TJATTUI_URL") {
        Ok(url) => (Some(url), None),
        Err(_) => (cfg.url, cfg.tls_fingerprint),
    };
    let Some(url) = url else {
        bail!(
            "no relay url: run `tjattui setup`, or set `url` in {} or TJATTUI_URL",
            path.display()
        );
    };
    if !SCHEMES.iter().any(|p| url.starts_with(p)) {
        bail!("relay url must start with tcp://, tls://, ws:// or wss://");
    }
    let pin = pin.as_deref().map(parse_fingerprint).transpose()?;
    let password = match (env::var("TJATTUI_PASSWORD").ok(), cfg.password_command) {
        (Some(p), _) => p,
        (None, Some(cmd)) => {
            let out = Command::new("sh")
                .arg("-c")
                .arg(&cmd)
                .output()
                .context("run password_command")?;
            if !out.status.success() {
                bail!(
                    "password_command failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
            String::from_utf8(out.stdout)?
                .trim_end_matches(['\r', '\n'])
                .to_string()
        }
        (None, None) => bail!(
            "no password: run `tjattui setup`, or set `password_command` in {} or TJATTUI_PASSWORD",
            path.display()
        ),
    };
    if password.contains(['\r', '\n']) {
        bail!("the password has a line break");
    }
    Ok(Settings {
        url,
        password,
        pin,
        theme,
        ui: cfg.ui,
        path,
    })
}

// The [ui] table of the file, to see a change that the user made by hand.
pub fn load_ui(path: &Path) -> Result<UiConfig> {
    let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let cfg: Config = toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    Ok(cfg.ui)
}

// Writes only the keys that differ from old, the [ui] that the file had. So a key that the user
// changed by hand stays. toml_edit keeps the comments and layout of the rest of the file.
pub fn save_ui(path: &Path, old: &UiConfig, ui: &UiConfig) -> Result<()> {
    let text = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .with_context(|| format!("parse {}", path.display()))?;
    let t = doc
        .entry("ui")
        .or_insert(toml_edit::table())
        .as_table_like_mut()
        .context("ui is not a table")?;
    macro_rules! put {
        ($key:literal, $field:ident, $v:expr) => {
            if old.$field != ui.$field {
                // The spaces and the comment after the old value stay.
                let mut v = toml_edit::Value::from($v);
                if let Some(old) = t.get($key).and_then(toml_edit::Item::as_value) {
                    *v.decor_mut() = old.decor().clone();
                }
                t.insert($key, v.into());
            }
        };
    }
    put!("minimal", minimal, ui.minimal);
    put!("buffer_list", buffer_list, ui.buffer_list);
    put!("side_panels", side_panels, ui.side_panels);
    put!("stats", stats, ui.stats);
    put!("timestamps", timestamps, ui.timestamps);
    put!("joins_parts", joins_parts, ui.joins_parts);
    put!("style", style, ui.style.name());
    put!("hide_image_urls", hide_image_urls, ui.hide_image_urls);
    put!("image_size", image_size, ui.image_size.name());
    put!("grid_cols", grid_cols, ui.grid_cols as i64);
    put!("effects", effects, ui.effects);
    put!("nerd_icons", nerd_icons, ui.nerd_icons);
    put!("input_chip", input_chip, ui.input_chip);
    put!("mentions_here", mentions_here, ui.mentions_here);
    put!("notify", notify, ui.notify);
    put!("notify_private", notify_private, ui.notify_private);
    put!("notify_mentions", notify_mentions, ui.notify_mentions);
    put!("send_typing", send_typing, ui.send_typing);
    put!("mention_glow", mention_glow, ui.mention_glow);
    put!("previews", previews, ui.previews);
    put!("preview_videos", preview_videos, ui.preview_videos);
    put!("nick_width", nick_width, ui.nick_width as i64);
    put!(
        "nick_width_full",
        nick_width_full,
        ui.nick_width_full as i64
    );
    put!("air", air, ui.air.name());
    put!(
        "panels",
        panels,
        ui.panels.iter().collect::<toml_edit::Array>()
    );
    put!("list_width", list_width, ui.list_width as i64);
    put!("side_width", side_width, ui.side_width as i64);
    let mut sizes = toml_edit::InlineTable::new();
    for (k, v) in &ui.panel_sizes {
        sizes.insert(k, (*v as i64).into());
    }
    put!("panel_sizes", panel_sizes, sizes);
    put!("app_name", app_name, ui.app_name.as_str());
    put!("app_icon", app_icon, ui.app_icon.as_str());
    if let Some(name) = &ui.theme {
        put!("theme", theme, name.as_str());
    }
    put!(
        "hidden_buffers",
        hidden_buffers,
        ui.hidden_buffers.iter().collect::<toml_edit::Array>()
    );
    put!(
        "ignored_nicks",
        ignored_nicks,
        ui.ignored_nicks.iter().collect::<toml_edit::Array>()
    );
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    write(path, &doc.to_string()).with_context(|| format!("write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each commented key of the example is a real key with its default value.
    #[test]
    fn example_has_real_keys() {
        let text: String = include_str!("../config.example.toml")
            .lines()
            .filter(|l| !l.contains("url = \"tcp://"))
            .map(|l| match l.strip_prefix("# ") {
                Some(k) if k.starts_with('[') || k.contains(" = ") => k,
                _ => l,
            })
            .map(|l| format!("{l}\n"))
            .collect();
        let cfg: Config = toml::from_str(&text).unwrap();
        let ui = UiConfig {
            hidden_buffers: Vec::new(),
            ignored_nicks: Vec::new(),
            theme: None,
            ..cfg.ui
        };
        assert_eq!(ui, UiConfig::default());
        Theme::from_config(cfg.theme.unwrap()).unwrap();
    }

    #[test]
    fn saves_a_key_with_its_comment() {
        let path = env::temp_dir().join(format!("tjattui-comment-{}.toml", std::process::id()));
        let old = UiConfig::default();
        let new = UiConfig {
            stats: !old.stats,
            ..old.clone()
        };
        let v = new.stats;
        for (text, want) in [
            (
                "[ui]\nstats = 1 # mine\n",
                format!("[ui]\nstats = {v} # mine\n"),
            ),
            ("ui = { stats = 1 }\n", format!("ui = {{ stats = {v} }}\n")),
        ] {
            fs::write(&path, text).unwrap();
            save_ui(&path, &old, &new).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), want);
        }
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn keeps_read_marks() {
        let dir = env::temp_dir().join(format!("tjattui-marks-{}", std::process::id()));
        let path = dir.join("state").join("marks.json");
        assert!(load_marks(&path).is_empty());
        let marks = [("irc.libera.#a".to_string(), 42)].into();
        save_marks(&path, &marks).unwrap();
        assert_eq!(load_marks(&path), marks);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keeps_keys_changed_by_hand() {
        let dir = env::temp_dir().join(format!("tjattui-hand-{}", std::process::id()));
        let path = dir.join("config.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "[ui]\napp_name = \"mine\"\n").unwrap();
        // The client still has the old name in memory and changes only stats.
        let old = UiConfig::default();
        let ui = UiConfig {
            stats: false,
            ..UiConfig::default()
        };
        save_ui(&path, &old, &ui).unwrap();
        let back = load_ui(&path).unwrap();
        assert_eq!(back.app_name, "mine");
        assert!(!back.stats);
        assert_eq!(UiConfig::default().app_name, "tjattis");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saves_ui_and_keeps_comments() {
        let dir = env::temp_dir().join(format!("tjattui-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "# keep me\nurl = \"tcp://x:1\"\n").unwrap();
        let ui = UiConfig {
            stats: false,
            hidden_buffers: vec!["relay.list".into()],
            ..Default::default()
        };
        save_ui(&path, &UiConfig::default(), &ui).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# keep me\n"));
        let cfg: Config = toml::from_str(&text).unwrap();
        assert!(!cfg.ui.stats && cfg.ui.buffer_list);
        assert_eq!(cfg.ui.hidden_buffers, vec!["relay.list"]);
        assert_eq!(cfg.ui.style, MsgStyle::Slack);
        assert_eq!(cfg.ui.panels, PANELS);
        let ui = UiConfig {
            side_width: 40,
            panel_sizes: [("links".to_string(), 12)].into(),
            ..Default::default()
        };
        save_ui(&path, &UiConfig::default(), &ui).unwrap();
        let cfg: Config = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(cfg.ui.side_width, 40);
        assert_eq!(cfg.ui.panel_sizes.get("links"), Some(&12));
        let ui: UiConfig = toml::from_str("style = \"rail\"\npanels = [\"links\"]").unwrap();
        assert_eq!(
            (ui.style, ui.panels),
            (MsgStyle::Rail, vec!["links".to_string()])
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saves_the_finer_switches_and_the_ignored_nicks() {
        let dir = std::env::temp_dir().join(format!("tjattui-finer-{}", std::process::id()));
        let path = dir.join("config.toml");
        let old = UiConfig::default();
        let ui = UiConfig {
            notify_private: false,
            notify_mentions: false,
            send_typing: true,
            mention_glow: false,
            preview_videos: false,
            ignored_nicks: vec!["linkbot".into()],
            ..old.clone()
        };
        save_ui(&path, &old, &ui).unwrap();
        assert_eq!(load_ui(&path).unwrap(), ui);
        fs::remove_dir_all(dir).unwrap();
    }
}
