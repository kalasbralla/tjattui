use std::collections::{HashMap, VecDeque};

use anyhow::{Result, bail};
use image::DynamicImage;
use ratatui_image::FontSize;
use ratatui_image::protocol::StatefulProtocol;
use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use tokio::sync::mpsc::UnboundedSender;

use crate::model::Buffer;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_HTML: usize = 512 * 1024;
const MAX_SIDE: u32 = 160;
const MAX_VIEW: u32 = 1024;
const MAX_READY: usize = 32;
const PER_BUFFER: usize = 30;
pub const IMAGE_ROWS: usize = 6;
pub const IMAGE_COLS: u16 = 24;

pub enum Fetch {
    Image {
        thumb: DynamicImage,
        full: DynamicImage,
    },
    Card(Card),
    Other,
}

pub type Fetched = (String, Result<Fetch>);

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub site: String,
    pub title: String,
    pub text: String,
}

pub struct Thumb {
    pub proto: StatefulProtocol,
    // The rows that the thumbnail fills.
    pub rows: usize,
    // The image for the big view, at most MAX_VIEW px.
    pub full: DynamicImage,
}

pub enum Preview {
    Loading,
    Failed,
    Skip,
    Card(Card),
    Image(Box<Thumb>),
}

#[derive(Default)]
pub struct Cache {
    map: HashMap<String, Preview>,
    ready: VecDeque<String>,
}

impl Cache {
    pub fn contains(&self, url: &str) -> bool {
        self.map.contains_key(url)
    }

    pub fn get(&self, url: &str) -> Option<&Preview> {
        self.map.get(url)
    }

    pub fn get_mut(&mut self, url: &str) -> Option<&mut Preview> {
        self.map.get_mut(url)
    }

    // An image pushed out of the cache becomes Failed, so it is not downloaded again.
    pub fn insert(&mut self, url: String, p: Preview) {
        if matches!(p, Preview::Image(..)) {
            if self.ready.len() == MAX_READY
                && let Some(old) = self.ready.pop_front()
            {
                self.map.insert(old, Preview::Failed);
            }
            self.ready.push_back(url.clone());
        }
        self.map.insert(url, p);
    }
}

// The rows that the image fills when Resize::Fit puts it into IMAGE_COLS x IMAGE_ROWS cells.
pub fn image_rows(w: u32, h: u32, font: FontSize) -> usize {
    let (cw, ch) = (font.width.max(1) as u32, font.height.max(1) as u32);
    let max_w = IMAGE_COLS as u32 * cw;
    let h = if w > max_w { h * max_w / w } else { h };
    (h.div_ceil(ch) as usize).clamp(1, IMAGE_ROWS)
}

pub fn mime(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn newest_urls(b: &Buffer) -> impl Iterator<Item = &str> {
    b.lines
        .iter()
        .rev()
        .flat_map(|l| l.urls.iter().rev().map(move |r| &l.message[r.clone()]))
}

// The newest URLs of the buffer, then the URLs on the screen.
pub fn wanted(b: &Buffer, visible: &[String], cache: &Cache) -> Vec<String> {
    let mut urls: Vec<&str> = Vec::new();
    for u in newest_urls(b) {
        if urls.len() == PER_BUFFER {
            break;
        }
        if !urls.contains(&u) {
            urls.push(u);
        }
    }
    for u in visible {
        if !urls.contains(&u.as_str()) {
            urls.push(u);
        }
    }
    urls.into_iter()
        .filter(|u| !cache.contains(u))
        .map(String::from)
        .collect()
}

fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let end = rest.find(['/', ':', '?', '#']).unwrap_or(rest.len());
    rest[..end].trim_start_matches("www.").to_string()
}

fn decode(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let ent = rest.find(';').filter(|&j| j <= 10).map(|j| &rest[1..j]);
        let c = ent.and_then(|e| match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => match e.strip_prefix("#x").or_else(|| e.strip_prefix("#X")) {
                Some(h) => u32::from_str_radix(h, 16).ok(),
                None => e.strip_prefix('#').and_then(|n| n.parse().ok()),
            }
            .and_then(char::from_u32),
        });
        match (c, ent) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e.len() + 2..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut at = 0;
    while let Some(i) = lower[at..].find(name) {
        let start = at + i;
        at = start + name.len();
        if !lower[..start].ends_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let Some(rest) = lower[at..].trim_start().strip_prefix('=') else {
            continue;
        };
        let v = lower.len() - rest.trim_start().len();
        return match tag[v..].chars().next()? {
            q @ ('"' | '\'') => tag[v + 1..].find(q).map(|n| &tag[v + 1..v + 1 + n]),
            _ => Some(tag[v..].split_ascii_whitespace().next()?),
        };
    }
    None
}

fn meta_tags(html: &str) -> Vec<(String, &str)> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<meta") {
        let start = at + i + 5;
        let end = lower[start..].find('>').map_or(html.len(), |n| start + n);
        let tag = &html[start..end];
        if let (Some(k), Some(v)) = (
            attr(tag, "property").or_else(|| attr(tag, "name")),
            attr(tag, "content"),
        ) {
            out.push((k.to_ascii_lowercase(), v));
        }
        at = end;
    }
    out
}

fn title_tag(html: &str) -> Option<&str> {
    let lower = html.to_ascii_lowercase();
    let s = lower.find("<title")?;
    let s = s + lower[s..].find('>')? + 1;
    let e = s + lower[s..].find("</title")?;
    Some(&html[s..e])
}

pub fn parse_card(html: &str, url: &str) -> Option<Card> {
    let meta = meta_tags(html);
    let get = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            meta.iter()
                .find(|(m, v)| m == k && !v.trim().is_empty())
                .map(|(_, v)| decode(v))
        })
    };
    let title = get(&["og:title"])
        .or_else(|| title_tag(html).map(decode).filter(|t| !t.is_empty()))
        .or_else(|| get(&["twitter:title"]))?;
    let text = get(&["og:description", "description", "twitter:description"])
        .filter(|t| *t != title)
        .unwrap_or_default();
    Some(Card {
        site: get(&["og:site_name"]).unwrap_or_else(|| host(url)),
        title,
        text,
    })
}

// YouTube sends no og tags to a client without a consent cookie, so its oEmbed API gives the card.
fn is_youtube(url: &str) -> bool {
    matches!(
        host(url).as_str(),
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be"
    )
}

#[derive(Deserialize)]
struct Oembed {
    title: String,
    #[serde(default)]
    author_name: String,
}

fn oembed_card(json: &[u8]) -> Result<Card> {
    let o: Oembed = serde_json::from_slice(json)?;
    Ok(Card {
        site: "YouTube".to_string(),
        title: o.title,
        text: o.author_name,
    })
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

async fn fetch(client: &reqwest::Client, url: &str) -> Result<Fetch> {
    if is_youtube(url) {
        let api = reqwest::Url::parse_with_params(
            "https://www.youtube.com/oembed",
            [("url", url), ("format", "json")],
        )?;
        let resp = client.get(api).send().await?.error_for_status()?;
        return Ok(Fetch::Card(oembed_card(&resp.bytes().await?)?));
    }
    let mut resp = client.get(url).send().await?.error_for_status()?;
    let ct = mime(
        resp.headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or(""),
    );
    if ct == "text/html" {
        let (body, _) = read(&mut resp, MAX_HTML).await?;
        let html = String::from_utf8_lossy(&body);
        return Ok(parse_card(&html, url).map_or(Fetch::Other, Fetch::Card));
    }
    if !ct.starts_with("image/") {
        return Ok(Fetch::Other);
    }
    if resp.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
        bail!("image is larger than {MAX_BYTES} bytes");
    }
    let (body, complete) = read(&mut resp, MAX_BYTES).await?;
    if !complete {
        bail!("image is larger than {MAX_BYTES} bytes");
    }
    tokio::task::spawn_blocking(move || -> Result<Fetch> {
        let full = shrink(image::load_from_memory(&body)?, MAX_VIEW);
        Ok(Fetch::Image {
            thumb: shrink(full.clone(), MAX_SIDE),
            full,
        })
    })
    .await?
}

fn shrink(img: DynamicImage, max: u32) -> DynamicImage {
    if img.width() > max || img.height() > max {
        img.thumbnail(max, max)
    } else {
        img
    }
}

pub fn spawn(client: reqwest::Client, url: String, tx: UnboundedSender<Fetched>) {
    tokio::spawn(async move {
        let res = fetch(&client, &url).await;
        let _ = tx.send((url, res));
    });
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::model::{Kind, Line};
    use ratatui_image::picker::Picker;

    fn line(message: &str) -> Line {
        Line {
            time: 0,
            prefix: String::new(),
            nick: None,
            message: message.to_string(),
            urls: crate::proto::find_urls(message),
            kind: Kind::Msg,
            highlight: false,
            own: false,
        }
    }

    pub fn buffer(messages: &[&str]) -> Buffer {
        Buffer {
            lines: messages.iter().map(|m| line(m)).collect(),
            ..Buffer::default()
        }
    }

    pub fn image() -> Preview {
        let img = DynamicImage::new_rgba8(1, 1);
        Preview::Image(Box::new(Thumb {
            proto: Picker::halfblocks().new_resize_protocol(img.clone()),
            rows: IMAGE_ROWS,
            full: img,
        }))
    }

    #[test]
    fn reads_mime() {
        assert_eq!(mime("IMAGE/JPEG; charset=x"), "image/jpeg");
        assert_eq!(mime("text/html"), "text/html");
        assert_eq!(mime(""), "");
    }

    #[test]
    fn wants_newest_uncached() {
        let mut msgs: Vec<String> = (0..32).map(|i| format!("http://h/{i}.png")).collect();
        msgs.push("again http://h/31.png and http://h/a.png".to_string());
        let b = buffer(&msgs.iter().map(String::as_str).collect::<Vec<_>>());
        let mut cache = Cache::default();
        cache.insert("http://h/10.png".to_string(), Preview::Loading);
        let visible = vec!["http://h/1.png".to_string(), "http://h/a.png".to_string()];
        let want = wanted(&b, &visible, &cache);
        let expect: Vec<String> = std::iter::once("a".to_string())
            .chain((3..=31).rev().filter(|&i| i != 10).map(|i| i.to_string()))
            .chain(std::iter::once("1".to_string()))
            .map(|n| format!("http://h/{n}.png"))
            .collect();
        assert_eq!(want, expect);
    }

    #[test]
    fn keeps_32_images() {
        let mut cache = Cache::default();
        for i in 0..=MAX_READY {
            cache.insert(format!("u{i}"), image());
        }
        assert!(matches!(cache.get("u0"), Some(Preview::Failed)));
        assert!(matches!(cache.get("u1"), Some(Preview::Image(..))));
        assert!(matches!(cache.get("u32"), Some(Preview::Image(..))));
        assert_eq!(cache.ready.len(), MAX_READY);
    }

    #[test]
    fn parses_og_tags() {
        let html = r#"<html><head><title>Fallback</title>
            <META property="og:site_name" content="BBC News">
            <meta property='og:title' content='Lula wins &amp; &quot;more&quot;'>
            <meta name="description" content="Plain">
            <meta content="The   president&#39;s &#x263A; text" property="og:description" />
            </head>"#;
        let c = parse_card(html, "https://www.bbc.com/news/1").unwrap();
        assert_eq!(c.site, "BBC News");
        assert_eq!(c.title, "Lula wins & \"more\"");
        assert_eq!(c.text, "The president's \u{263A} text");
    }

    #[test]
    fn falls_back_to_title_and_host() {
        let html = "<head><title>\n  Page &lt;one&gt; </title><meta name=description content=short></head>";
        let c = parse_card(html, "https://www.example.org:8080/x?y").unwrap();
        assert_eq!(c.site, "example.org");
        assert_eq!(c.title, "Page <one>");
        assert_eq!(c.text, "short");
    }

    #[test]
    fn drops_text_equal_to_title() {
        let html =
            r#"<meta property="og:title" content="Same"><meta name="description" content="Same">"#;
        assert_eq!(parse_card(html, "http://h/").unwrap().text, "");
    }

    #[test]
    fn no_title_no_card() {
        assert_eq!(parse_card("<p>hi</p>", "http://h/"), None);
        assert_eq!(parse_card("<title> </title>", "http://h/"), None);
    }

    #[test]
    fn reads_youtube_oembed() {
        assert!(is_youtube("https://www.youtube.com/watch?v=x"));
        assert!(is_youtube("https://youtu.be/x?si=y"));
        assert!(!is_youtube("https://notyoutube.com/x"));
        let c =
            oembed_card(br#"{"title":"Twelve - Orca","author_name":"Daniel L.","type":"video"}"#)
                .unwrap();
        assert_eq!(c.site, "YouTube");
        assert_eq!(c.title, "Twelve - Orca");
        assert_eq!(c.text, "Daniel L.");
        assert!(oembed_card(b"Not Found").is_err());
    }

    #[test]
    fn counts_image_rows() {
        let font = FontSize {
            width: 10,
            height: 20,
        };
        assert_eq!(image_rows(160, 90, font), 5);
        assert_eq!(image_rows(160, 160, font), IMAGE_ROWS);
        assert_eq!(image_rows(400, 100, font), 3);
        assert_eq!(image_rows(1, 1, font), 1);
    }

    #[test]
    fn keeps_unknown_entities() {
        assert_eq!(decode("a & b &copy; c&d;"), "a & b &copy; c&d;");
    }
}
