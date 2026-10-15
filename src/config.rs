use std::env;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub url: Option<String>,
    pub password_command: Option<String>,
}

pub fn path() -> PathBuf {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("tjattui").join("config.toml")
}

pub fn load() -> Result<(String, String)> {
    let path = path();
    let cfg: Config = match std::fs::read_to_string(&path) {
        Ok(s) => toml::from_str(&s).with_context(|| format!("parse {}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    let url = env::var("TJATTUI_URL").ok().or(cfg.url);
    let Some(url) = url else {
        bail!("no relay url: set `url` in {} or TJATTUI_URL", path.display());
    };
    if !["tcp://", "ws://", "wss://"].iter().any(|p| url.starts_with(p)) {
        bail!("relay url must start with tcp://, ws:// or wss://");
    }
    let password = match (env::var("TJATTUI_PASSWORD").ok(), cfg.password_command) {
        (Some(p), _) => p,
        (None, Some(cmd)) => {
            let out = Command::new("sh").arg("-c").arg(&cmd).output().context("run password_command")?;
            if !out.status.success() {
                bail!("password_command failed: {}", String::from_utf8_lossy(&out.stderr).trim());
            }
            String::from_utf8(out.stdout)?.trim_end_matches(['\r', '\n']).to_string()
        }
        (None, None) => bail!("no password: set `password_command` in {} or TJATTUI_PASSWORD", path.display()),
    };
    Ok((url, password))
}
