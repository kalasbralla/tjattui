use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Result, bail};

use crate::relay::{self, SCHEMES};
use crate::tls::Untrusted;

const DEFAULT: &str = "tcp://127.0.0.1:9000";

const WEECHAT_HELP: &str = r#"In WeeChat, make a relay with a password:

  /secure set relay <password>
  /set relay.network.password "${sec.data.relay}"
  /relay add weechat 9000

Then give tcp://<host>:9000 here. That connection is not encrypted. Over the internet, use a
relay with TLS (/relay add tls.weechat 9001) and give tls://<host>:9001, or a web proxy with
its wss:// address. How to make the certificate:
https://github.com/kalasbralla/tjattui/blob/main/docs/relay.md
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
    if SCHEMES.iter().any(|p| s.starts_with(p)) {
        return s.to_string();
    }
    if s.contains(':') {
        format!("tcp://{s}")
    } else {
        format!("tcp://{s}:9000")
    }
}

// The address of the first weechat relay in the [port] section of a relay.conf, one without TLS
// if there is one. WeeChat before 4.0 has ssl for tls. The api relay is another protocol.
pub fn relay_address(conf: &str) -> Option<String> {
    let mut section = "";
    let mut tls = None;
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
            && !parts.contains(&"unix")
            && let Ok(port) = port.trim().parse::<u16>()
        {
            if !parts.iter().any(|p| *p == "tls" || *p == "ssl") {
                return Some(format!("tcp://127.0.0.1:{port}"));
            }
            tls.get_or_insert(port);
        }
    }
    tls.map(|port| format!("tls://127.0.0.1:{port}"))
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
        let url = relay_address(&fs::read_to_string(&p).ok()?)?;
        Some((url, p))
    })
}

// Set url, password_command and tls_fingerprint, and keep the rest. A new file starts from the
// example.
pub fn write_config(path: &Path, url: &str, password_file: &Path, pin: Option<&str>) -> Result<()> {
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
    match pin {
        Some(p) => doc["tls_fingerprint"] = toml_edit::value(p),
        None => {
            doc.remove("tls_fingerprint");
        }
    }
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

fn yes(answer: &str) -> bool {
    ["y", "yes"].contains(&answer.trim().to_lowercase().as_str())
}

// Connects, and asks about a certificate that no known authority signed. Gives the version of
// WeeChat and the fingerprint that the user accepted. The password goes out only after the yes.
async fn connect(url: &str, password: &str) -> Result<(String, Option<String>)> {
    let e = match relay::check(url, password, None).await {
        Ok(version) => return Ok((version, None)),
        Err(e) => e,
    };
    let Some(cert) = e.downcast_ref::<Untrusted>() else {
        return Err(e);
    };
    println!("the certificate needs your yes.");
    match &cert.problem {
        None => println!(
            "No known authority signed it. This is normal for a certificate that you made yourself."
        ),
        Some(p) => println!(
            "Warning: {p}.\nThe relay can be a different server. Accept it only if you know the reason."
        ),
    }
    println!("Its SHA-256 fingerprint is\n\n  {}\n", cert.fingerprint);
    println!("To compare, give this command on the machine of WeeChat:\n");
    println!("  openssl x509 -noout -fingerprint -sha256 -in ~/.config/weechat/tls/relay.pem\n");
    let answer = ask("Is it the same, and do you trust it? [y/N]: ")?;
    if !yes(&answer) {
        bail!("the certificate is not accepted");
    }
    print!("Connecting to {url} ... ");
    io::stdout().flush()?;
    let version = relay::check(url, password, Some(&cert.fingerprint)).await?;
    Ok((version, Some(cert.fingerprint.clone())))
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
        match connect(&url, &password).await {
            Ok((version, pin)) => {
                println!("connected to WeeChat {version}.");
                let file = path.with_file_name("password");
                save_password(&file, &password)?;
                write_config(path, &url, &file, pin.as_deref())?;
                println!("Saved {} and {}.", path.display(), file.display());
                println!(
                    "\nWeeChat does not pass on the emoji reactions and typing notices of others (IRCv3).\n\
                     tjattui can add two triggers to your WeeChat for them. F1 can remove them again."
                );
                // The setup is done, so no answer is a no.
                let answer = ask("Add the triggers? [y/N]: ").unwrap_or_default();
                if yes(&answer) {
                    match relay::add_triggers(&url, &password, pin.as_deref()).await {
                        Ok(true) => println!("The triggers are added."),
                        Ok(false) => println!("WeeChat did not add the triggers."),
                        Err(e) => println!("The triggers are not added: {e:#}"),
                    }
                }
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
                default = match url.strip_prefix("tcp://") {
                    Some(addr) if e.contains("use tls://") => format!("tls://{addr}"),
                    _ => url,
                };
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
    fn relay_address_of_weechat() {
        let conf = "[network]\nbind_address = \"\"\n\n[port]\napi = 9003\ntls.weechat = 9001\nipv4.weechat = 9002\nweechat = 9000\n\n[path]\n";
        assert_eq!(relay_address(conf).as_deref(), Some("tcp://127.0.0.1:9002"));
        for name in ["tls", "ipv4.tls", "ssl"] {
            assert_eq!(
                relay_address(&format!("[port]\napi = 9003\n{name}.weechat = 9001\n")).as_deref(),
                Some("tls://127.0.0.1:9001")
            );
        }
        assert_eq!(relay_address("[port]\napi = 9003\n"), None);
        assert_eq!(relay_address("[look]\nweechat = 9000\n"), None);
    }

    #[test]
    fn relay_urls() {
        assert_eq!(relay_url("box"), "tcp://box:9000");
        assert_eq!(relay_url(" box:9001 "), "tcp://box:9001");
        assert_eq!(relay_url("tcp://box:9000"), "tcp://box:9000");
        assert_eq!(relay_url("tls://box:9001"), "tls://box:9001");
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
        write_config(&path, "tcp://box:9000", &pw, None).unwrap();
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
        let pw = dir.join("password");
        write_config(&path, "tls://new:9001", &pw, Some("AA:BB")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("tls_fingerprint = \"AA:BB\""), "{text}");
        let doc: toml_edit::DocumentMut = text.parse().unwrap();
        assert_eq!(doc["tls_fingerprint"].as_str(), Some("AA:BB"));
        write_config(&path, "wss://new/weechat", &pw, None).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("tls_fingerprint"));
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
