use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::{Instant, interval, sleep, timeout};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use crate::proto::{self, Message, Obj};

// The lines come after the answer to BUFFERS, one message for each buffer. The lines of all
// buffers in one message can be larger than MAX_FRAME.
pub fn sync_commands() -> Vec<String> {
    vec![
        BUFFERS.to_string(),
        "(nicklist) nicklist".to_string(),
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
const PING: Duration = Duration::from_secs(30);

pub const BUFFERS: &str = "(buffers) hdata buffer:gui_buffers(*) number,full_name,short_name,title,hidden,local_variables";

pub enum Event {
    Connected(String),
    Message(Message),
    Down(String),
}

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

enum Rx {
    Tcp(OwnedReadHalf),
    Ws(SplitStream<Ws>),
}

enum Tx {
    Tcp(OwnedWriteHalf),
    Ws(SplitSink<Ws, WsMessage>),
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
    async fn send(&mut self, cmd: &str) -> Result<()> {
        let line = format!("{cmd}\n");
        match self {
            Tx::Tcp(w) => w.write_all(line.as_bytes()).await?,
            Tx::Ws(w) => w.send(WsMessage::text(line)).await?,
        }
        Ok(())
    }
}

async fn connect(url: &str) -> Result<(Rx, Tx)> {
    if let Some(addr) = url.strip_prefix("tcp://") {
        let s = TcpStream::connect(addr).await?;
        s.set_nodelay(true)?;
        let (r, w) = s.into_split();
        return Ok((Rx::Tcp(r), Tx::Tcp(w)));
    }
    let (ws, _) = tokio_tungstenite::connect_async(url).await?;
    let (w, r) = ws.split();
    Ok((Rx::Ws(r), Tx::Ws(w)))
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
    events: UnboundedSender<Event>,
) -> UnboundedSender<String> {
    let (tx, mut cmds) = unbounded_channel();
    tokio::spawn(async move {
        loop {
            while cmds.try_recv().is_ok() {}
            let reason = match session(&url, &password, &events, &mut cmds).await {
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

// Connect, log in and ask the version, the same steps as a real session.
async fn login(url: &str, password: &str) -> Result<(Rx, Tx, Vec<u8>, String)> {
    let (mut rx, mut tx) = timeout(Duration::from_secs(10), connect(url))
        .await
        .context("connect timed out")?
        .with_context(|| format!("connect to {url}"))?;
    let mut acc = Vec::new();

    tx.send("(handshake) handshake password_hash_algo=plain,compression=zlib")
        .await?;
    let hs = timeout(WAIT, read_message(&mut rx, &mut acc))
        .await
        .context(
            "handshake timed out: is it a weechat relay? Make it with `/relay add weechat <port>`",
        )??;
    let field = |key: &str| match hs.objects.first() {
        Some(Obj::Htb(pairs)) => pairs
            .iter()
            .find(|(k, _)| k.as_str() == Some(key))
            .and_then(|(_, v)| v.as_str())
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    };
    let algo = field("password_hash_algo");
    if algo != "plain" {
        bail!("relay does not accept plain password auth (got {algo:?})");
    }
    if field("totp") == "on" {
        bail!("relay asks for TOTP, which tjattui does not support");
    }

    tx.send(&format!("init password={}", password.replace(',', "\\,")))
        .await?;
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
pub async fn check(url: &str, password: &str) -> Result<String> {
    Ok(login(url, password).await?.3)
}

async fn session(
    url: &str,
    password: &str,
    events: &UnboundedSender<Event>,
    cmds: &mut UnboundedReceiver<String>,
) -> Result<()> {
    let (mut rx, mut tx, mut acc, version) = login(url, password).await?;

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
