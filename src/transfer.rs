// Files between tjattis users. The sender offers a file with a CTCP through the relay, and
// magic-wormhole moves it: end to end encrypted, direct when it can, through its relay when the
// routers block it. A user of another client sees only an unknown CTCP.
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

use crate::model::Line;

// Paused: the client neither sends nor reads offers. To turn it on, build with
// `--features transfer` and put magic-wormhole-rs on the PATH in package.nix.
pub const ENABLED: bool = cfg!(feature = "transfer");

pub const CTCP: &str = "TJATTIS-FILE";
// An offer older than this is history, not a new offer.
pub const FRESH: i64 = 600;

#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub nick: String,
    pub code: String,
    pub size: u64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    // An offer to us that waits for accept or decline.
    Offered,
    // Our file waits for the other side, or the bytes move.
    Running,
    Done(PathBuf),
    Failed(String),
    Declined,
}

#[derive(Debug, Clone)]
pub struct Transfer {
    pub id: u64,
    pub incoming: bool,
    pub nick: String,
    pub name: String,
    pub size: u64,
    pub code: String,
    pub state: State,
}

// The id of a transfer and how its process ended.
pub type Finished = (u64, Result<PathBuf, String>);

// WeeChat shows an unknown CTCP to us as "Unknown CTCP requested by <nick>: TJATTIS-FILE
// <code> <size> <name>", with the nick in its nick_ tag. Our own query has the self_msg tag.
pub fn parse_offer(l: &Line) -> Option<Offer> {
    if l.own {
        return None;
    }
    let nick = l.nick.clone()?;
    let at = l.message.find(CTCP)?;
    let mut it = l.message[at + CTCP.len()..].split_whitespace();
    let code = it.next()?.to_string();
    let size = it.next()?.parse().ok()?;
    let name = safe_name(it.next()?);
    if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    Some(Offer {
        nick,
        code,
        size,
        name,
    })
}

// A file name without spaces, slashes or control characters, so it is one word in the CTCP and
// cannot leave the download folder.
pub fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_whitespace() || c.is_control() || c == '/' || c == '\\' {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim_start_matches('.');
    if s.is_empty() {
        "file".to_string()
    } else {
        s.to_string()
    }
}

// The nameplate is a number, the rest is the secret of the PAKE: 80 random bits.
pub fn new_code() -> String {
    use std::io::Read;
    let mut b = [0u8; 12];
    let _ = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b));
    let plate = 100 + (u16::from_be_bytes([b[0], b[1]]) % 900);
    let secret: String = b[2..].iter().map(|x| format!("{x:02x}")).collect();
    format!("{plate}-tjattis-{secret}")
}

pub fn human(n: u64) -> String {
    match n {
        n if n >= 1 << 30 => format!("{:.1} GB", n as f64 / (1u64 << 30) as f64),
        n if n >= 1 << 20 => format!("{:.1} MB", n as f64 / (1u64 << 20) as f64),
        n if n >= 1 << 10 => format!("{:.1} KB", n as f64 / 1024.0),
        n => format!("{n} B"),
    }
}

pub fn download_dir() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    home.join("Downloads").join("tjattis")
}

// The package puts wormhole-rs on the PATH. A local build without it gets it from nixpkgs.
fn wormhole() -> Command {
    let found = std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("wormhole-rs").is_file()));
    let mut c = if found {
        Command::new("wormhole-rs")
    } else {
        let mut c = Command::new("nix");
        c.args(["run", "nixpkgs#magic-wormhole-rs", "--"]);
        c
    };
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    c
}

fn run(id: u64, mut cmd: Command, out: PathBuf, tx: UnboundedSender<Finished>) {
    tokio::spawn(async move {
        let res = match cmd.output().await {
            Ok(o) if o.status.success() => Ok(out),
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr)
                .lines()
                .last()
                .unwrap_or("wormhole failed")
                .to_string()),
            Err(e) => Err(format!("run wormhole-rs: {e}")),
        };
        let _ = tx.send((id, res));
    });
}

pub fn send(id: u64, path: &Path, code: &str, name: &str, tx: UnboundedSender<Finished>) {
    let mut c = wormhole();
    c.args(["send", "--no-qr", "--code", code, "--rename", name])
        .arg(path);
    run(id, c, path.to_path_buf(), tx);
}

pub fn receive(id: u64, code: &str, name: &str, tx: UnboundedSender<Finished>) {
    let dir = download_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut c = wormhole();
    c.args(["receive", "--noconfirm", "--out-dir"])
        .arg(&dir)
        .arg(code);
    run(id, c, dir.join(name), tx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;

    fn line(msg: &str, own: bool) -> Line {
        Line {
            time: 0,
            prefix: String::new(),
            nick: Some("ann".into()),
            message: msg.into(),
            urls: Vec::new(),
            paint: Vec::new(),
            kind: Kind::Msg,
            highlight: false,
            own,
            ..Default::default()
        }
    }

    #[test]
    fn reads_offers() {
        let o = parse_offer(&line(
            "Unknown CTCP requested by ann: TJATTIS-FILE 123-tjattis-ab 2048 my.png",
            false,
        ))
        .unwrap();
        assert_eq!(o.code, "123-tjattis-ab");
        assert_eq!(
            (o.size, o.name.as_str(), o.nick.as_str()),
            (2048, "my.png", "ann")
        );
        assert!(parse_offer(&line("CTCP query to ann: TJATTIS-FILE 1-a 2 x", true)).is_none());
        assert!(parse_offer(&line("TJATTIS-FILE 1-a;rm 2 x", false)).is_none());
        assert!(parse_offer(&line("hello", false)).is_none());
    }

    #[test]
    fn makes_names_and_codes() {
        assert_eq!(safe_name("my cat.png"), "my_cat.png");
        assert_eq!(safe_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_name("..."), "file");
        let c = new_code();
        assert!(c.contains("-tjattis-") && c.len() > 30 && c != new_code());
        assert_eq!(human(2048), "2.0 KB");
    }
}
