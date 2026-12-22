use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use ring::rand::{SecureRandom, SystemRandom};
use ring::{digest, pbkdf2};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, interval, sleep, timeout};
use tokio_rustls::TlsConnector;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream};

use crate::proto::{self, Message, Obj};
use crate::tls::{Tls, Untrusted, hex};

pub const SCHEMES: [&str; 4] = ["tcp://", "tls://", "ws://", "wss://"];

// The lines come after the answer to BUFFERS, one message for each buffer. The lines of all
// buffers in one message can be larger than MAX_FRAME.
pub fn sync_commands() -> Vec<String> {
    vec![
        BUFFERS.to_string(),
        "(nicklist) nicklist".to_string(),
        TRIGGER.to_string(),
        "sync".to_string(),
    ]
}

// first_line(*) gives each line that WeeChat keeps in memory, oldest first. WeeChat keeps
// weechat.history.max_buffer_lines_number lines per buffer, 4096 by default.
pub fn lines(ptr: &str) -> String {
    format!(
        "(lines) hdata buffer:{ptr}/own_lines/first_line(*)/data \
         id,buffer,date,displayed,prefix,message,highlight,notify_level,tags_array"
    )
}

const WAIT: Duration = Duration::from_secs(10);
// A lost connection shows after three of these. What the user sends until then is lost.
const PING: Duration = Duration::from_secs(10);

pub const BUFFERS: &str = "(buffers) hdata buffer:gui_buffers(*) number,full_name,short_name,title,hidden,local_variables,input_multiline";

// No event tells when a network gets or loses messages with line breaks.
pub fn multiline(ptr: &str) -> String {
    format!("(multiline) hdata buffer:{ptr} input_multiline")
}

// The trigger plugin has no hdata, but the option of a trigger is there while the trigger is.
pub const TRIGGER: &str = "(trigger) infolist option 0 trigger.trigger.tjattui*.enabled";

// WeeChat has the account of a nick only in this list (irc_nick_add_to_infolist).
pub fn account(ptr: &str, server: &str, channel: &str, nick: &str) -> String {
    format!("(account:{ptr}) infolist irc_nick 0 {server},{channel},{nick}")
}

pub enum Event {
    Connected(String),
    Message(Message),
    Down(String),
}

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

enum Rx {
    // A TCP stream, plain or with TLS.
    Tcp(Box<dyn AsyncRead + Send + Unpin>),
    Ws(SplitStream<Ws>),
}

enum Sink {
    Tcp(Box<dyn AsyncWrite + Send + Unpin>),
    Ws(SplitSink<Ws, WsMessage>),
}

struct Tx {
    sink: Sink,
    // The relay takes escaped commands (WeeChat 4.0 and newer).
    escape: bool,
}

impl Rx {
    async fn chunk(&mut self) -> Result<Vec<u8>> {
        match self {
            Rx::Tcp(r) => {
                let mut b = vec![0; 64 * 1024];
                let n = r.read(&mut b).await?;
                if n == 0 {
                    bail!("connection closed");
                }
                b.truncate(n);
                Ok(b)
            }
            Rx::Ws(r) => loop {
                match r
                    .next()
                    .await
                    .ok_or_else(|| anyhow!("connection closed"))??
                {
                    WsMessage::Binary(b) => return Ok(b.to_vec()),
                    WsMessage::Close(_) => bail!("connection closed"),
                    _ => {}
                }
            },
        }
    }
}

impl Tx {
    fn new(sink: Sink) -> Self {
        Self {
            sink,
            escape: false,
        }
    }

    async fn send(&mut self, cmd: &str) -> Result<()> {
        let line = one_line(cmd, self.escape) + "\n";
        match &mut self.sink {
            Sink::Tcp(w) => {
                w.write_all(line.as_bytes()).await?;
                w.flush().await?;
            }
            Sink::Ws(w) => w.send(WsMessage::text(line)).await?,
        }
        Ok(())
    }
}

// A line break would end the command and start another one.
fn one_line(cmd: &str, escape: bool) -> String {
    if escape {
        cmd.replace('\\', "\\\\").replace('\n', "\\n")
    } else {
        cmd.replace('\n', " ")
    }
}

async fn tcp(addr: &str) -> Result<TcpStream> {
    let port = addr.rsplit_once(':').map(|(_, p)| p.parse::<u16>());
    if !matches!(port, Some(Ok(_))) {
        bail!(
            "the address must end with a port, for example {}:9000",
            host(addr)
        );
    }
    let s = timeout(WAIT, TcpStream::connect(addr))
        .await
        .context("connect timed out")??;
    s.set_nodelay(true)?;
    Ok(s)
}

// The name in the certificate: the address with no port, and no brackets around an IPv6 address.
fn host(addr: &str) -> &str {
    addr.rsplit_once(':')
        .map_or(addr, |(h, _)| h)
        .trim_matches(['[', ']'])
}

async fn connect(url: &str, pin: Option<&str>) -> Result<(Rx, Tx)> {
    if let Some(addr) = url.strip_prefix("tcp://") {
        let (r, w) = tcp(addr).await?.into_split();
        return Ok((Rx::Tcp(Box::new(r)), Tx::new(Sink::Tcp(Box::new(w)))));
    }
    let tls = Tls::new(pin)?;
    if let Some(addr) = url.strip_prefix("tls://") {
        let name = ServerName::try_from(host(addr).to_string())?;
        let s = tcp(addr).await?;
        let s = timeout(
            WAIT,
            TlsConnector::from(tls.config.clone()).connect(name, s),
        )
        .await
        .context("TLS handshake timed out: use tcp:// if the relay was made without `tls.`")?
        .map_err(|e| tls.explain(e))?;
        let (r, w) = tokio::io::split(s);
        return Ok((Rx::Tcp(Box::new(r)), Tx::new(Sink::Tcp(Box::new(w)))));
    }
    let connector = Connector::Rustls(tls.config.clone());
    let ws = tokio_tungstenite::connect_async_tls_with_config(url, None, false, Some(connector));
    let (ws, _) = timeout(WAIT, ws)
        .await
        .context("connect timed out")?
        .map_err(|e| tls.explain(e))?;
    let (w, r) = ws.split();
    Ok((Rx::Ws(r), Tx::new(Sink::Ws(w))))
}

async fn read_message(rx: &mut Rx, acc: &mut Vec<u8>) -> Result<Message> {
    loop {
        if let Some(f) = proto::next_frame(acc)? {
            return proto::decode(&f);
        }
        acc.extend(rx.chunk().await?);
    }
}

pub fn spawn(
    url: String,
    password: String,
    pin: Option<String>,
    events: UnboundedSender<Event>,
) -> UnboundedSender<String> {
    let (tx, mut cmds) = unbounded_channel();
    tokio::spawn(async move {
        loop {
            while cmds.try_recv().is_ok() {}
            let reason = match session(&url, &password, pin.as_deref(), &events, &mut cmds).await {
                Ok(()) => return,
                Err(e) => format!("{e:#}"),
            };
            if events.send(Event::Down(reason)).is_err() {
                return;
            }
            sleep(Duration::from_secs(5)).await;
        }
    });
    tx
}

// The answer to a hash algorithm, `init password_hash=`. The hash takes the bytes of the salt, not
// its hex digits: https://weechat.org/files/doc/weechat/stable/weechat_relay_weechat.en.html#command_init
fn password_hash(algo: &str, salt: &[u8], iterations: &str, password: &str) -> Result<String> {
    let salted = [salt, password.as_bytes()].concat();
    let salt_hex = hex(salt);
    let stretch = |algo, len| -> Result<String> {
        let n = iterations.parse().context("bad password_hash_iterations")?;
        let mut out = vec![0; len];
        pbkdf2::derive(algo, n, salt, password.as_bytes(), &mut out);
        Ok(format!("{salt_hex}:{iterations}:{}", hex(&out)))
    };
    let rest = match algo {
        "sha256" => format!(
            "{salt_hex}:{}",
            hex(digest::digest(&digest::SHA256, &salted).as_ref())
        ),
        "sha512" => format!(
            "{salt_hex}:{}",
            hex(digest::digest(&digest::SHA512, &salted).as_ref())
        ),
        "pbkdf2+sha256" => stretch(pbkdf2::PBKDF2_HMAC_SHA256, digest::SHA256_OUTPUT_LEN)?,
        "pbkdf2+sha512" => stretch(pbkdf2::PBKDF2_HMAC_SHA512, digest::SHA512_OUTPUT_LEN)?,
        _ => bail!("relay and tjattui have no password hash algorithm in common (got {algo:?})"),
    };
    Ok(format!("{algo}:{rest}"))
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    s.as_bytes()
        .chunks(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok())
        .collect()
}

// Connect, log in and ask the version, the same steps as a real session.
async fn login(url: &str, password: &str, pin: Option<&str>) -> Result<(Rx, Tx, Vec<u8>, String)> {
    let (mut rx, mut tx) = connect(url, pin)
        .await
        .map_err(|e| match e.is::<Untrusted>() {
            true => e,
            false => e.context(format!("connect to {url}")),
        })?;
    let mut acc = Vec::new();

    // The relay takes the strongest algorithm that it allows too.
    tx.send(
        "(handshake) handshake password_hash_algo=\
         plain:sha256:sha512:pbkdf2+sha256:pbkdf2+sha512,compression=zlib,escape_commands=on",
    )
    .await?;
    let hs = timeout(WAIT, read_message(&mut rx, &mut acc))
        .await
        .context(
            "handshake timed out: is it a weechat relay? Make it with `/relay add weechat <port>`",
        )?
        // A relay with TLS closes a plain connection and gives no reason.
        .map_err(|e| match url.starts_with("tcp://") && acc.is_empty() {
            true => e.context("no answer: use tls:// if the relay was made with `tls.`"),
            false => e,
        })?;
    let field = |key: &str| match hs.objects.first() {
        Some(Obj::Htb(pairs)) => pairs
            .iter()
            .find(|(k, _)| k.as_str() == Some(key))
            .and_then(|(_, v)| v.as_str())
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    };
    tx.escape = field("escape_commands") == "on";
    let algo = field("password_hash_algo");
    if field("totp") == "on" {
        bail!("relay asks for TOTP, which tjattui does not support");
    }

    let init = if algo == "plain" {
        format!("init password={}", password.replace(',', "\\,"))
    } else {
        let mut salt = unhex(&field("nonce")).context("bad nonce")?;
        let mut mine = [0; 16];
        SystemRandom::new()
            .fill(&mut mine)
            .map_err(|_| anyhow!("no random bytes"))?;
        salt.extend(mine);
        let hash = password_hash(&algo, &salt, &field("password_hash_iterations"), password)?;
        format!("init password_hash={hash}")
    };
    tx.send(&init).await?;
    tx.send("(version) info version").await?;
    let version = match timeout(WAIT, read_message(&mut rx, &mut acc))
        .await
        .context("init timed out")?
    {
        Ok(m) => match m.objects.first() {
            Some(Obj::Inf(_, v)) => v.clone().unwrap_or_default(),
            _ => String::new(),
        },
        Err(_) => bail!("relay closed the connection after init (wrong password?)"),
    };
    Ok((rx, tx, acc, version))
}

// The setup uses this to test an address and a password.
pub async fn check(url: &str, password: &str, pin: Option<&str>) -> Result<String> {
    Ok(login(url, password, pin).await?.3)
}

// Adds the triggers, and looks if WeeChat has them.
pub async fn add_triggers(url: &str, password: &str, pin: Option<&str>) -> Result<bool> {
    let (mut rx, mut tx, mut acc, _) = login(url, password, pin).await?;
    for cmd in crate::react::ADD_TRIGGERS {
        tx.send(&format!("input core.weechat {cmd}")).await?;
    }
    // WeeChat runs an input a moment after it reads it (relay-weechat-protocol.c, "delay").
    tokio::time::sleep(Duration::from_millis(300)).await;
    tx.send(TRIGGER).await?;
    let answer = timeout(WAIT, read_message(&mut rx, &mut acc)).await??;
    Ok(crate::model::has_trigger(&answer))
}

async fn session(
    url: &str,
    password: &str,
    pin: Option<&str>,
    events: &UnboundedSender<Event>,
    cmds: &mut UnboundedReceiver<String>,
) -> Result<()> {
    let (mut rx, mut tx, mut acc, version) = login(url, password, pin).await?;

    for c in sync_commands() {
        tx.send(&c).await?;
    }
    let _ = events.send(Event::Connected(version));

    // A half-open connection after a suspend gives no error, so a ping finds it.
    let mut ping = interval(PING);
    let mut seen = Instant::now();
    loop {
        tokio::select! {
            chunk = rx.chunk() => {
                acc.extend(chunk?);
                seen = Instant::now();
                while let Some(f) = proto::next_frame(&mut acc)? {
                    if events.send(Event::Message(proto::decode(&f)?)).is_err() {
                        return Ok(());
                    }
                }
            }
            _ = ping.tick() => {
                if seen.elapsed() > 3 * PING {
                    bail!("no data from the relay for {} s", (3 * PING).as_secs());
                }
                tx.send("ping").await?;
            }
            cmd = cmds.recv() => match cmd {
                Some(c) => tx.send(&c).await?,
                None => return Ok(()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_break_never_starts_a_command() {
        assert_eq!(one_line("a\\n\n/quit", true), "a\\\\n\\n/quit");
        assert_eq!(one_line("a\\n\n/quit", false), "a\\n /quit");
    }

    // The examples of the WeeChat relay protocol, the password is "test". The document has no
    // example for pbkdf2+sha512: that hash is from hashlib.pbkdf2_hmac of Python.
    #[test]
    fn password_hashes_of_the_document() {
        let salt = "85b1ee00695a5b254e14f4885538df0da4b73207f5aae4";
        let bytes = unhex(salt).unwrap();
        let hash = |algo| password_hash(algo, &bytes, "100000", "test").unwrap();
        assert_eq!(
            hash("sha256"),
            format!(
                "sha256:{salt}:2c6ed12eb0109fca3aedc03bf03d9b6e804cd60a23e1731fd17794da423e21db"
            )
        );
        assert_eq!(
            hash("sha512"),
            format!(
                "sha512:{salt}:0a1f0172a542916bd86e0cbceebc1c38ed791f6be246120452825f0d74ef1078\
                 c79e9812de8b0ab3dfaf598b6ca14522374ec6a8653a46df3f96a6b54ac1f0f8"
            )
        );
        assert_eq!(
            hash("pbkdf2+sha256"),
            format!(
                "pbkdf2+sha256:{salt}:100000:\
                 ba7facc3edb89cd06ae810e29ced85980ff36de2bb596fcf513aaab626876440"
            )
        );
        assert_eq!(
            hash("pbkdf2+sha512"),
            format!(
                "pbkdf2+sha512:{salt}:100000:\
                 5bd4b3d0c2a58bef25fe4f40b5170d3cff88b33ca9556d850ef275be4a387eaa\
                 122ff5a406798b84feb93886e41cd800206833ad86c196b9ab86e3738f13702d"
            )
        );
        assert!(password_hash("", &bytes, "", "test").is_err());
        assert!(password_hash("pbkdf2+sha256", &bytes, "0", "test").is_err());
    }

    #[tokio::test]
    async fn an_address_without_a_port_says_so() {
        for addr in ["box", "box:9001/", "box:"] {
            let e = tcp(addr).await.unwrap_err().to_string();
            assert!(e.contains("port, for example box:9000"), "{e}");
        }
    }

    #[test]
    fn host_of_an_address() {
        assert_eq!(host("box:9001"), "box");
        assert_eq!(host("192.0.2.1:9001"), "192.0.2.1");
        assert_eq!(host("[::1]:9001"), "::1");
    }
}
