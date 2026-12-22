// Downloads the links. They come from other people, so only public addresses are allowed.
use std::io::Cursor;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use image::DynamicImage;
use reqwest::header::CONTENT_TYPE;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::timeout;

use super::card::{host, is_video_site, is_youtube, oembed_card, parse_card, ytdlp_card};
use super::pixels::shrink;
use super::{Card, Fetch, Fetched, Pics, disk};

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_HTML: usize = 512 * 1024;
const MAX_SIDE: u32 = 160;

// A video poster fills VIDEO_COLS cells, so it keeps more pixels than a thumbnail.
const POSTER_SIDE: u32 = 480;
const MAX_VIEW: u32 = 1024;
const TOOL_TIMEOUT: Duration = Duration::from_secs(25);

// Downloads, decodes and yt-dlp runs at the same time.
static FETCHES: Semaphore = Semaphore::const_new(4);

pub fn mime(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

// Links come from other people, so previews do not go to loopback, LAN or tailnet addresses.
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, ..] = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.is_multicast()
                || a == 0
                || (a == 100 && (64..128).contains(&b)))
        }
        IpAddr::V6(v) => match v.to_ipv4_mapped() {
            Some(v4) => public(IpAddr::V4(v4)),
            None => {
                let seg = v.segments()[0];
                !(v.is_loopback()
                    || v.is_unspecified()
                    || v.is_multicast()
                    || seg & 0xfe00 == 0xfc00
                    || seg & 0xffc0 == 0xfe80)
            }
        },
    }
}

// A literal IP in the URL does not go through the resolver, so it is checked here.
fn public_url(url: &reqwest::Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|h| {
            h.trim_start_matches('[')
                .trim_end_matches(']')
                .parse::<IpAddr>()
                .map_or(true, public)
        })
}

struct PublicDns;

impl reqwest::dns::Resolve for PublicDns {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|a| public(a.ip()))
                .collect();
            if addrs.is_empty() {
                return Err(format!("{} has no public address", name.as_str()).into());
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

// Wikimedia sites answer 403 without a User-Agent, https://meta.wikimedia.org/wiki/User-Agent_policy
pub fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("tjattui/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(10))
        .dns_resolver(std::sync::Arc::new(PublicDns))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() >= 10 || !public_url(a.url()) {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .build()?)
}

async fn tool(cmd: &str, args: &[&str]) -> Result<Vec<u8>> {
    let proxy = media_proxy().await?;
    let out = timeout(
        TOOL_TIMEOUT,
        Command::new(cmd)
            .args(args)
            .env("http_proxy", proxy)
            .env_remove("no_proxy")
            .kill_on_drop(true)
            .stdin(std::process::Stdio::null())
            .output(),
    )
    .await
    .with_context(|| format!("{cmd} timed out"))?
    .with_context(|| format!("run {cmd}"))?;
    if !out.status.success() {
        bail!(
            "{cmd} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out.stdout)
}

// ffmpeg and ffprobe look up names and follow redirects themselves. They do it through this
// proxy, so they reach only public addresses too. It gives the address of the proxy.
pub async fn media_proxy() -> Result<String> {
    static PORT: tokio::sync::OnceCell<u16> = tokio::sync::OnceCell::const_new();
    let port = PORT
        .get_or_try_init(|| async {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
            let port = listener.local_addr()?.port();
            tokio::spawn(async move {
                while let Ok((client, _)) = listener.accept().await {
                    tokio::spawn(proxy(client));
                }
            });
            anyhow::Ok(port)
        })
        .await?;
    Ok(format!("http://127.0.0.1:{port}"))
}

async fn proxy(mut client: tokio::net::TcpStream) -> Result<()> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16 * 1024 {
            bail!("the request is too long");
        }
        head.push(client.read_u8().await?);
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let mut words = text.split(' ');
    let connect = words.next() == Some("CONNECT");
    let target = words.next().unwrap_or("");
    let url = if connect {
        reqwest::Url::parse(&format!("https://{target}"))?
    } else {
        reqwest::Url::parse(target)?
    };
    let host = url.host_str().context("no host")?;
    let port = url.port_or_known_default().context("no port")?;
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
        .await?
        .filter(|a| public(a.ip()))
        .collect();
    if addrs.is_empty() {
        client.write_all(b"HTTP/1.1 403 Forbidden\r\n\r\n").await?;
        return Ok(());
    }
    let mut server = tokio::net::TcpStream::connect(&addrs[..]).await?;
    if connect {
        client.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?;
    } else {
        server.write_all(&head).await?;
    }
    tokio::io::copy_bidirectional(&mut client, &mut server).await?;
    Ok(())
}

async fn site_card(client: &reqwest::Client, url: &str) -> Result<Card> {
    match tool(
        "yt-dlp",
        &[
            "-j",
            "--no-playlist",
            "--no-warnings",
            "--skip-download",
            "--",
            url,
        ],
    )
    .await
    {
        Ok(json) => ytdlp_card(&json),
        Err(e) if is_youtube(url) => {
            let api = reqwest::Url::parse_with_params(
                "https://www.youtube.com/oembed",
                [("url", url), ("format", "json")],
            )?;
            let resp = client.get(api).send().await?.error_for_status()?;
            oembed_card(&resp.bytes().await?).context(e)
        }
        Err(e) => Err(e),
    }
}

// ffmpeg opens the URL itself, so it may not follow a playlist to other hosts or protocols.
pub const MEDIA_PROTOCOLS: &str = "http,https,tls,tcp,httpproxy";
pub const MEDIA_FORMATS: &str = "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,mpegts,flv,ogg,gif";

// A direct video file: the file name, the duration from ffprobe and a frame from ffmpeg.
async fn file_card(url: &str) -> (Card, Option<Pics>) {
    let name = url
        .split(['?', '#'])
        .next()
        .and_then(|p| p.rsplit('/').next())
        .unwrap_or("video")
        .to_string();
    let duration = tool(
        "ffprobe",
        &[
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
            "-protocol_whitelist",
            MEDIA_PROTOCOLS,
            "-format_whitelist",
            MEDIA_FORMATS,
            url,
        ],
    )
    .await
    .ok()
    .and_then(|o| String::from_utf8_lossy(&o).trim().parse::<f64>().ok())
    .map(|d| d.round() as u64);
    let frame = tool(
        "ffmpeg",
        &[
            "-nostdin",
            "-loglevel",
            "error",
            "-ss",
            "1",
            "-protocol_whitelist",
            MEDIA_PROTOCOLS,
            "-format_whitelist",
            MEDIA_FORMATS,
            "-i",
            url,
            "-frames:v",
            "1",
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "-",
        ],
    )
    .await
    .ok();
    let pics = match frame {
        Some(png) => decode(png, true).await.ok(),
        None => None,
    };
    let card = Card {
        site: host(url),
        title: name,
        duration,
        video: true,
        ..Card::default()
    };
    (card, pics)
}

// Returns the body and true, or the first `max` bytes and false.
async fn read(resp: &mut reqwest::Response, max: usize) -> Result<(Vec<u8>, bool)> {
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > max {
            body.truncate(max);
            return Ok((body, false));
        }
    }
    Ok((body, true))
}

async fn decode(body: Vec<u8>, poster: bool) -> Result<Pics> {
    tokio::task::spawn_blocking(move || decode_pics(&body, poster)).await?
}

pub(super) fn decode_pics(body: &[u8], poster: bool) -> Result<Pics> {
    let full = shrink(decode_image(body)?, MAX_VIEW);
    let side = if poster { POSTER_SIDE } else { MAX_SIDE };
    Ok(Pics {
        thumb: shrink(full.clone(), side),
        full,
    })
}

// The default limits of image allow 512 MiB per image, and a small PNG can claim that much.
fn decode_image(body: &[u8]) -> Result<DynamicImage> {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let mut r = image::ImageReader::new(Cursor::new(body)).with_guessed_format()?;
    r.limits(limits);
    Ok(r.decode()?)
}

async fn read_image(resp: &mut reqwest::Response, poster: bool) -> Result<Pics> {
    if resp.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
        bail!("image is larger than {MAX_BYTES} bytes");
    }
    let (body, complete) = read(resp, MAX_BYTES).await?;
    if !complete {
        bail!("image is larger than {MAX_BYTES} bytes");
    }
    decode(body, poster).await
}

fn content_type(resp: &reqwest::Response) -> String {
    mime(
        resp.headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or(""),
    )
}

// The og:image or the video thumbnail of a card. A card without it is still a card.
async fn card_pics(client: &reqwest::Client, card: &Card) -> Option<Pics> {
    let url = card.image.as_deref()?;
    if !public_url(&reqwest::Url::parse(url).ok()?) {
        return None;
    }
    let mut resp = client.get(url).send().await.ok()?.error_for_status().ok()?;
    if !content_type(&resp).starts_with("image/") {
        return None;
    }
    read_image(&mut resp, card.video).await.ok()
}

async fn fetch(client: &reqwest::Client, url: &str, videos: bool) -> Result<Fetch> {
    if !public_url(&reqwest::Url::parse(url)?) {
        bail!("not a public address");
    }
    if !videos && is_video_site(url) {
        return Ok(Fetch::Other);
    }
    let _permit = FETCHES.acquire().await?;
    if is_video_site(url)
        && let Ok(card) = site_card(client, url).await
    {
        let pics = card_pics(client, &card).await;
        return Ok(Fetch::Card(card, pics));
    }
    let mut resp = client.get(url).send().await?.error_for_status()?;
    let ct = content_type(&resp);
    if ct == "text/html" {
        let (body, _) = read(&mut resp, MAX_HTML).await?;
        let html = String::from_utf8_lossy(&body);
        let Some(card) = parse_card(&html, url) else {
            return Ok(Fetch::Other);
        };
        let pics = card_pics(client, &card).await;
        return Ok(Fetch::Card(card, pics));
    }
    if ct.starts_with("video/") {
        drop(resp);
        if !videos {
            return Ok(Fetch::Other);
        }
        let (card, pics) = file_card(url).await;
        return Ok(Fetch::Card(card, pics));
    }
    if !ct.starts_with("image/") {
        return Ok(Fetch::Other);
    }
    Ok(Fetch::Image(read_image(&mut resp, false).await?))
}

pub async fn load(
    client: reqwest::Client,
    url: String,
    videos: bool,
    tx: UnboundedSender<Fetched>,
) {
    let file = disk::path(&url, videos);
    let kept = file.clone();
    let kept = tokio::task::spawn_blocking(move || disk::read(&kept)).await;
    let res = match kept {
        Ok(Some(p)) => Ok(p),
        _ => match fetch(&client, &url, videos).await {
            Ok(p) => tokio::task::spawn_blocking(move || {
                let _ = disk::write(&file, &p);
                p
            })
            .await
            .map_err(Into::into),
            e => e,
        },
    };
    let _ = tx.send((url, res));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mime() {
        assert_eq!(mime("IMAGE/JPEG; charset=x"), "image/jpeg");
        assert_eq!(mime("text/html"), "text/html");
        assert_eq!(mime(""), "");
    }

    #[tokio::test]
    async fn the_media_proxy_blocks_private_addresses() {
        let addr = media_proxy().await.unwrap();
        for line in [
            "CONNECT 127.0.0.1:443",
            "CONNECT [::1]:443",
            "GET http://localhost:9/a",
            "GET http://192.168.1.1/admin",
        ] {
            let mut s = tokio::net::TcpStream::connect(&addr["http://".len()..])
                .await
                .unwrap();
            let req = format!("{line} HTTP/1.1\r\n\r\n");
            s.write_all(req.as_bytes()).await.unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).await.unwrap();
            assert!(out.starts_with("HTTP/1.1 403"), "{line}: {out}");
        }
    }

    #[test]
    fn blocks_private_addresses() {
        let ok = |u: &str| public_url(&reqwest::Url::parse(u).unwrap());
        assert!(ok("https://example.org/a"));
        assert!(ok("http://93.184.216.34/"));
        assert!(!ok("http://127.0.0.1:8080/"));
        assert!(!ok("http://192.168.1.1/"));
        assert!(!ok("http://100.100.100.100/"));
        assert!(!ok("http://[::1]/"));
        assert!(!ok("http://[::ffff:10.0.0.1]/"));
        assert!(!ok("http://[fd7a:115c:a1e0::1]/"));
        assert!(!ok("file:///etc/passwd"));
    }
}
