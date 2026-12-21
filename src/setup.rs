use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Result, bail};

use crate::relay;

const DEFAULT: &str = "tcp://127.0.0.1:9000";

const WEECHAT_HELP: &str = r#"In WeeChat, make a relay with a password:

  /secure set relay <password>
  /set relay.network.password "${sec.data.relay}"
  /relay add weechat 9000

Then give tcp://<host>:9000 here. Over the internet, put the relay behind a TLS proxy
and give its wss:// address. tjattui sends the password as plain text.
"#;

// "host", "host:port", http(s) and ws(s) addresses all give a relay url.
pub fn relay_url(input: &str) -> String {
    let s = input.trim();
    if let Some(rest) = s.strip_prefix("https://") {
        return format!("wss://{rest}");
    }
    if let Some(rest) = s.strip_prefix("http://") {
        return format!("ws://{rest}");
    }
    if ["tcp://", "ws://", "wss://"]
        .iter()
        .any(|p| s.starts_with(p))
    {
        return s.to_string();
    }
    if s.contains(':') {
        format!("tcp://{s}")
    } else {
        format!("tcp://{s}:9000")
    }
}

// The port of the first plain weechat relay in the [port] section of a relay.conf.
// A tls relay needs a TLS proxy, and api is another protocol, so both are left out.
pub fn relay_port(conf: &str) -> Option<u16> {
    let mut section = "";
    for line in conf.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
            continue;
        }
        let Some((name, port)) = line.split_once('=') else {
            continue;
        };
        let parts: Vec<&str> = name.trim().split('.').collect();
        if section == "[port]"
            && parts.last() == Some(&"weechat")
            && !parts.iter().any(|p| *p == "tls" || *p == "unix")
        {
            return port.trim().parse().ok();
        }
    }
    None
}

// The relay of a WeeChat on this machine, and the relay.conf where it was found.
fn local_relay() -> Option<(String, PathBuf)> {
    let home = PathBuf::from(env::var_os("HOME")?);
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    [
        config.join("weechat/relay.conf"),
        home.join(".weechat/relay.conf"),
    ]
    .into_iter()
    .find_map(|p| {
        let port = relay_port(&fs::read_to_string(&p).ok()?)?;
        Some((format!("tcp://127.0.0.1:{port}"), p))
    })
}

// Set url and password_command and keep the rest. A new file starts from the example.
pub fn write_config(path: &Path, url: &str, password_file: &Path) -> Result<()> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            include_str!("../config.example.toml").to_string()
        }
        Err(e) => return Err(e.into()),
    };
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let file = password_file.display().to_string().replace('\'', r"'\''");
    doc["url"] = toml_edit::value(url);
    doc["password_command"] = toml_edit::value(format!("cat '{file}'"));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, doc.to_string())?;
    Ok(())
}

pub fn save_password(path: &Path, password: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, "")?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    fs::write(path, format!("{password}\n"))?;
    Ok(())
}

fn ask(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line)? == 0 {
        bail!("no input");
    }
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

// stty turns the echo off, so the password does not show.
fn ask_hidden(prompt: &str) -> Result<String> {
    let _ = Command::new("stty").arg("-echo").status();
    let answer = ask(prompt);
    let _ = Command::new("stty").arg("echo").status();
    println!();
    answer
}

pub async fn run(path: &Path) -> Result<()> {
    println!("tjattui setup: connect to a WeeChat relay.\n");
    print!("{WEECHAT_HELP}");
    let mut default = match local_relay() {
        Some((url, conf)) => {
            println!("\nFound a weechat relay in {}.", conf.display());
            url
        }
        None => DEFAULT.to_string(),
    };
    loop {
        let input = ask(&format!("\nRelay address [{default}]: "))?;
        let url = relay_url(if input.trim().is_empty() {
            &default
        } else {
            &input
        });
        let password = ask_hidden("Relay password: ")?;
        print!("Connecting to {url} ... ");
        io::stdout().flush()?;
        match relay::check(&url, &password).await {
            Ok(version) => {
                println!("connected to WeeChat {version}.");
                let file = path.with_file_name("password");
                save_password(&file, &password)?;
                write_config(path, &url, &file)?;
                println!("Saved {} and {}.", path.display(), file.display());
                return Ok(());
            }
            Err(e) => {
                let e = format!("{e:#}");
                println!("failed: {e}");
                if e.contains("Connection refused") {
                    println!(
                        "Is WeeChat running with a relay on that port? In WeeChat: /relay listrelay"
                    );
                }
                println!("Try again, or press Ctrl-C to stop.");
                default = url;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn relay_port_of_weechat() {
        let conf = "[network]\nbind_address = \"\"\n\n[port]\napi = 9003\ntls.weechat = 9001\nipv4.weechat = 9002\nweechat = 9000\n\n[path]\n";
        assert_eq!(relay_port(conf), Some(9002));
        assert_eq!(relay_port("[port]\napi = 9003\ntls.weechat = 9001\n"), None);
        assert_eq!(relay_port("[look]\nweechat = 9000\n"), None);
    }

    #[test]
    fn relay_urls() {
        assert_eq!(relay_url("box"), "tcp://box:9000");
        assert_eq!(relay_url(" box:9001 "), "tcp://box:9001");
        assert_eq!(relay_url("tcp://box:9000"), "tcp://box:9000");
        assert_eq!(relay_url("ws://box/weechat"), "ws://box/weechat");
        assert_eq!(relay_url("wss://box/weechat"), "wss://box/weechat");
        assert_eq!(relay_url("http://box/weechat"), "ws://box/weechat");
        assert_eq!(relay_url("https://box/weechat"), "wss://box/weechat");
    }

    #[test]
    fn new_config_from_example() {
        let dir = env::temp_dir().join(format!("tjattui-setup-new-{}", std::process::id()));
        let path = dir.join("tjattui").join("config.toml");
        let pw = dir.join("tjattui").join("password");
        write_config(&path, "tcp://box:9000", &pw).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let doc: toml_edit::DocumentMut = text.parse().unwrap();
        assert_eq!(doc["url"].as_str(), Some("tcp://box:9000"));
        assert_eq!(
            doc["password_command"].as_str(),
            Some(format!("cat '{}'", pw.display()).as_str())
        );
        assert!(text.contains("# [ui]"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn existing_config_keeps_the_rest() {
        let dir = env::temp_dir().join(format!("tjattui-setup-old-{}", std::process::id()));
        let path = dir.join("config.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            &path,
            "# mine\nurl = \"tcp://old:1\"\n\n[ui]\nstyle = \"rail\"\n",
        )
        .unwrap();
        write_config(&path, "wss://new/weechat", &dir.join("password")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\n"));
        assert!(text.contains("url = \"wss://new/weechat\""));
        assert!(text.contains("style = \"rail\""));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn password_file_is_private() {
        let dir = env::temp_dir().join(format!("tjattui-setup-pw-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("password");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        save_password(&path, "s3cret").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "s3cret\n");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
