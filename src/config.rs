use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::theme::{Theme, ThemeConfig};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub url: Option<String>,
    pub password_command: Option<String>,
    pub theme: Option<ThemeConfig>,
    #[serde(default)]
    pub ui: UiConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    pub minimal: bool,
    pub buffer_list: bool,
    pub side_panels: bool,
    pub stats: bool,
    pub timestamps: bool,
    pub joins_parts: bool,
    pub hidden_buffers: Vec<String>,
    pub ignored_nicks: Vec<String>,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            minimal: false,
            buffer_list: true,
            side_panels: true,
            stats: true,
            timestamps: true,
            joins_parts: true,
            hidden_buffers: Vec::new(),
            ignored_nicks: Vec::new(),
        }
    }
}

pub struct Settings {
    pub url: String,
    pub password: String,
    pub theme: Theme,
    pub ui: UiConfig,
    pub path: PathBuf,
}

pub fn path() -> PathBuf {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("tjattui").join("config.toml")
}

pub fn load() -> Result<Settings> {
    let path = path();
    let cfg: Config = match fs::read_to_string(&path) {
        Ok(s) => toml::from_str(&s).with_context(|| format!("parse {}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    let theme =
        Theme::from_config(cfg.theme).with_context(|| format!("[theme] in {}", path.display()))?;
    let url = env::var("TJATTUI_URL").ok().or(cfg.url);
    let Some(url) = url else {
        bail!(
            "no relay url: set `url` in {} or TJATTUI_URL",
            path.display()
        );
    };
    if !["tcp://", "ws://", "wss://"]
        .iter()
        .any(|p| url.starts_with(p))
    {
        bail!("relay url must start with tcp://, ws:// or wss://");
    }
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
            "no password: set `password_command` in {} or TJATTUI_PASSWORD",
            path.display()
        ),
    };
    Ok(Settings {
        url,
        password,
        theme,
        ui: cfg.ui,
        path,
    })
}

// toml_edit keeps the comments and layout of the rest of the file.
pub fn save_ui(path: &Path, ui: &UiConfig) -> Result<()> {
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
        .as_table_mut()
        .context("ui is not a table")?;
    t["minimal"] = toml_edit::value(ui.minimal);
    t["buffer_list"] = toml_edit::value(ui.buffer_list);
    t["side_panels"] = toml_edit::value(ui.side_panels);
    t["stats"] = toml_edit::value(ui.stats);
    t["timestamps"] = toml_edit::value(ui.timestamps);
    t["joins_parts"] = toml_edit::value(ui.joins_parts);
    t["hidden_buffers"] = toml_edit::value(ui.hidden_buffers.iter().collect::<toml_edit::Array>());
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, doc.to_string()).with_context(|| format!("write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        save_ui(&path, &ui).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# keep me\n"));
        let cfg: Config = toml::from_str(&text).unwrap();
        assert!(!cfg.ui.stats && cfg.ui.buffer_list);
        assert_eq!(cfg.ui.hidden_buffers, vec!["relay.list"]);
        fs::remove_dir_all(&dir).unwrap();
    }
}
