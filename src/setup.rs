use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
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
    loop {
        let input = ask(&format!("\nRelay address [{DEFAULT}]: "))?;
        let url = relay_url(if input.trim().is_empty() {
            DEFAULT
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
            Err(e) => println!("failed: {e:#}\nTry again, or press Ctrl-C to stop."),
        }
    }
}
