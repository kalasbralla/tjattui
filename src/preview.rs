use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use image::DynamicImage;
use ratatui_image::FontSize;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::StatefulProtocol;
use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::timeout;

use crate::config::ImageSize;
use crate::model::Buffer;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_HTML: usize = 512 * 1024;
const MAX_SIDE: u32 = 160;
// A video poster fills VIDEO_COLS cells, so it keeps more pixels than a thumbnail.
const POSTER_SIDE: u32 = 480;
const MAX_VIEW: u32 = 1024;
const MAX_READY: usize = 32;
const PER_BUFFER: usize = 30;
const TOOL_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_CARDS: usize = 2000;
const MAX_TITLE: usize = 200;
const MAX_TEXT: usize = 400;
// Downloads, decodes and yt-dlp runs at the same time.
static FETCHES: Semaphore = Semaphore::const_new(4);
pub const IMAGE_ROWS: usize = 6;
pub const IMAGE_COLS: u16 = 24;
pub const VIDEO_ROWS: usize = 12;
pub const VIDEO_COLS: u16 = 48;

// A thumbnail and the image for the big view.
pub struct Pics {
    pub thumb: DynamicImage,
    pub full: DynamicImage,
}

pub enum Fetch {
    Image(Pics),
    Card(Card, Option<Pics>),
    Other,
}

pub type Fetched = (String, Result<Fetch>);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card {
    pub site: String,
    pub title: String,
    pub text: String,
    pub author: String,
    // YYYY-MM-DD, or empty.
    pub date: String,
    // Seconds.
    pub duration: Option<u64>,
    pub views: Option<u64>,
    // The og:image of the page, or the thumbnail of the video.
    pub image: Option<String>,
    pub video: bool,
}

pub struct Thumb {
    pub proto: StatefulProtocol,
    // The cells that the thumbnail fills.
    pub rows: usize,
    pub cols: u16,
    // The image for the big view, at most MAX_VIEW px.
    pub full: DynamicImage,
    // A small copy, sized to its own cells, for the images grid, the link cards and the
    // profile. It has its own protocol, so neither copy is resized at each draw.
    pub mini: Option<Mini>,
}

pub struct Mini {
    pub proto: StatefulProtocol,
    pub rows: usize,
    pub cols: u16,
    // The bg that a tile was made with, None for other copies.
    pub bg: Option<ratatui::style::Color>,
}

// The box of the small copy of an image, and of the thumbnail of a card.
pub const CARD_BOX: (u16, usize) = (14, 3);
// The first width of a tile in the images grid. The panel sets the real one (App::tiles).
pub const TILE_COLS: u16 = 12;
// The space at the right and the bottom of a tile, in pixels in the color of bg.
const TILE_GAP: u32 = 3;

// A tile of cols cells: the middle of the image zoomed to a square that fills the cells, with
// a thin gap, so the tiles can touch.
pub fn tile(picker: &Picker, img: &DynamicImage, cols: u16, bg: ratatui::style::Color) -> Mini {
    let f = picker.font_size();
    let (fw, fh) = (f.width.max(1) as u32, f.height.max(1) as u32);
    let w = cols as u32 * fw;
    let rows = (w as f64 / fh as f64).round().max(1.0) as u32;
    let h = rows * fh;
    let side = w.min(h).saturating_sub(TILE_GAP).max(1);
    let pic = round(
        &img.resize_to_fill(side, side, image::imageops::FilterType::Triangle),
        bg,
    );
    let (r, g, b) = match bg {
        ratatui::style::Color::Rgb(r, g, b) => (r, g, b),
        _ => (0, 0, 0),
    };
    let mut out = image::RgbaImage::from_pixel(w, h, image::Rgba([r, g, b, 255]));
    let x = w.saturating_sub(TILE_GAP + side) / 2;
    let y = h.saturating_sub(TILE_GAP + side) / 2;
    image::imageops::overlay(&mut out, &pic.to_rgba8(), x as i64, y as i64);
    Mini {
        proto: picker.new_resize_protocol(DynamicImage::ImageRgba8(out)),
        rows: rows as usize,
        cols,
        bg: Some(bg),
    }
}

// Rounded corners: the pixels outside a circle of radius r in each corner go to bg, with a soft
// edge of one pixel.
pub fn round(img: &DynamicImage, bg: ratatui::style::Color) -> DynamicImage {
    let (br, bgc, bb) = match bg {
        ratatui::style::Color::Rgb(r, g, b) => (r as f32, g as f32, b as f32),
        _ => (0.0, 0.0, 0.0),
    };
    let mut out = img.to_rgba8();
    let (w, h) = out.dimensions();
    let r = (w.min(h) as f32 / 10.0).clamp(3.0, 14.0);
    for y in 0..h {
        for x in 0..w {
            let dx = if (x as f32) < r {
                r - x as f32 - 0.5
            } else if (x as f32) >= w as f32 - r {
                x as f32 + 0.5 - (w as f32 - r)
            } else {
                continue;
            };
            let dy = if (y as f32) < r {
                r - y as f32 - 0.5
            } else if (y as f32) >= h as f32 - r {
                y as f32 + 0.5 - (h as f32 - r)
            } else {
                continue;
            };
            // How much of the pixel is inside the corner circle.
            let k = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let p = out.get_pixel_mut(x, y);
            let mix = |c: u8, b: f32| (c as f32 * k + b * (1.0 - k)).round() as u8;
            *p = image::Rgba([mix(p[0], br), mix(p[1], bgc), mix(p[2], bb), 255]);
        }
    }
    DynamicImage::ImageRgba8(out)
}

// A 5 x 5 identicon of the nick, mirrored as a GitHub avatar, in a square of cols cells.
pub fn identicon(
    picker: &Picker,
    nick: &str,
    fg: ratatui::style::Color,
    bg: ratatui::style::Color,
    cols: u16,
) -> Mini {
    let rgb = |c: ratatui::style::Color| match c {
        ratatui::style::Color::Rgb(r, g, b) => image::Rgba([r, g, b, 255]),
        _ => image::Rgba([0, 0, 0, 255]),
    };
    let f = picker.font_size();
    let (fw, fh) = (f.width.max(1) as u32, f.height.max(1) as u32);
    let w = cols as u32 * fw;
    let rows = (w as f64 / fh as f64).round().max(1.0) as u32;
    let h = rows * fh;
    let h32 = nick
        .to_lowercase()
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    let side = w.min(h);
    let cell = side / 6;
    let (ox, oy) = ((w - cell * 5) / 2, (h - cell * 5) / 2);
    let mut img = image::RgbaImage::from_pixel(w, h, rgb(bg));
    for y in 0..5u32 {
        for x in 0..3u32 {
            if h32 >> (y * 3 + x) & 1 == 0 {
                continue;
            }
            for cx in [x, 4 - x] {
                for py in 0..cell {
                    for px in 0..cell {
                        img.put_pixel(ox + cx * cell + px, oy + y * cell + py, rgb(fg));
                    }
                }
            }
        }
    }
    Mini {
        proto: picker.new_resize_protocol(round(
            &DynamicImage::ImageRgba8(img),
            crate::theme::get().bg,
        )),
        rows: rows as usize,
        cols,
        bg: Some(bg),
    }
}

// The image fits into cols x rows cells. Mini keeps the cells that it fills, so the images can
// sit side by side with no space.
pub fn mini(picker: &Picker, img: &DynamicImage, (cols, rows): (u16, usize)) -> Mini {
    let f = picker.font_size();
    let (fw, fh) = (f.width.max(1) as f64, f.height.max(1) as f64);
    let (w, h) = (img.width().max(1) as f64, img.height().max(1) as f64);
    let s = (cols as f64 * fw / w).min(rows as f64 * fh / h).min(1.0);
    let c = ((w * s / fw).ceil() as u16).clamp(1, cols);
    let r = ((h * s / fh).ceil() as usize).clamp(1, rows);
    let side = (cols as f64 * fw).max(rows as f64 * fh).ceil() as u32;
    Mini {
        proto: picker.new_resize_protocol(round(
            &shrink(img.clone(), side.max(1)),
            crate::theme::get().card,
        )),
        rows: r,
        cols: c,
        bg: None,
    }
}

pub struct CardView {
    pub card: Card,
    pub thumb: Option<Thumb>,
    // The rows of the image slot under the card: the thumbnail, or the player of a video.
    pub rows: usize,
}

pub enum Preview {
    Loading,
    Failed,
    Skip,
    Card(Box<CardView>),
    Image(Box<Thumb>),
}

impl Preview {
    #[cfg(test)]
    pub fn card(card: Card) -> Self {
        Preview::Card(Box::new(CardView {
            card,
            thumb: None,
            rows: 0,
        }))
    }

    // The thumbnail of an image, or of a card.
    pub fn thumb(&self) -> Option<&Thumb> {
        match self {
            Preview::Image(t) => Some(t),
            Preview::Card(c) => c.thumb.as_ref(),
            _ => None,
        }
    }

    pub fn thumb_mut(&mut self) -> Option<&mut Thumb> {
        match self {
            Preview::Image(t) => Some(t),
            Preview::Card(c) => c.thumb.as_mut(),
            _ => None,
        }
    }
}

pub fn make_thumb(picker: &Picker, p: Pics, video: bool) -> Thumb {
    let (cols, max) = if video {
        (VIDEO_COLS, VIDEO_ROWS)
    } else {
        (IMAGE_COLS, IMAGE_ROWS)
    };
    let rows = fit_rows(
        p.thumb.width(),
        p.thumb.height(),
        picker.font_size(),
        cols,
        max,
    );
    let small = mini(picker, &p.full, CARD_BOX);
    Thumb {
        proto: picker.new_resize_protocol(round(&p.thumb, crate::theme::get().bg)),
        rows,
        cols,
        full: p.full,
        mini: Some(small),
    }
}

// The thumbnail of an image link, in the size of [ui] image_size.
pub fn image_thumb(picker: &Picker, full: DynamicImage, size: ImageSize) -> Thumb {
    let font = picker.font_size();
    let img = shrink(full.clone(), size.side());
    let rows = fit_rows(img.width(), img.height(), font, size.cols(), size.rows());
    let small = tile(picker, &full, TILE_COLS, crate::theme::get().bg);
    Thumb {
        proto: picker.new_resize_protocol(round(&img, crate::theme::get().bg)),
        rows,
        cols: size.cols(),
        full,
        mini: Some(small),
    }
}

#[derive(Default)]
pub struct Cache {
    map: HashMap<String, Preview>,
    ready: VecDeque<String>,
    // The links that the screen and the open buffer want now.
    wanted: HashSet<String>,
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

    // Keeps the images of these links, and gives the links that are not here yet.
    pub fn want(&mut self, urls: Vec<String>) -> Vec<String> {
        self.wanted = urls.iter().cloned().collect();
        urls.into_iter().filter(|u| !self.contains(u)).collect()
    }

    // The downloads stopped, so their links can load again later.
    pub fn drop_loading(&mut self) {
        self.map.retain(|_, p| !matches!(p, Preview::Loading));
    }

    // The links with no preview can load again, as the settings changed.
    pub fn drop_skipped(&mut self) {
        self.map.retain(|_, p| !matches!(p, Preview::Skip));
    }

    pub fn images_mut(&mut self) -> impl Iterator<Item = &mut Box<Thumb>> {
        self.map.values_mut().filter_map(|p| match p {
            Preview::Image(t) => Some(t),
            _ => None,
        })
    }

    // Only MAX_READY previews keep an image. The oldest one that is not wanted now goes out, and
    // it can load again later. When all are wanted, the oldest stays out, else it loads forever.
    pub fn insert(&mut self, url: String, p: Preview) {
        if p.thumb().is_some() {
            let spare = self.ready.iter().position(|u| !self.wanted.contains(u));
            if self.ready.len() == MAX_READY
                && let Some(old) = self.ready.remove(spare.unwrap_or(0))
            {
                match self.map.get_mut(&old) {
                    _ if spare.is_some() => {
                        self.map.remove(&old);
                    }
                    Some(Preview::Card(c)) => c.thumb = None,
                    _ => {
                        self.map.insert(old, Preview::Failed);
                    }
                }
            }
            self.ready.push_back(url.clone());
        }
        if self.map.len() >= MAX_CARDS && !self.map.contains_key(&url) {
            self.map.clear();
            self.ready.clear();
        }
        self.map.insert(url, p);
    }
}

// The rows that the image fills when Resize::Fit puts it into cols x max cells.
pub fn fit_rows(w: u32, h: u32, font: FontSize, cols: u16, max: usize) -> usize {
    let (cw, ch) = (font.width.max(1) as u32, font.height.max(1) as u32);
    let max_w = cols as u32 * cw;
    let h = if w > max_w { h * max_w / w } else { h };
    (h.div_ceil(ch) as usize).clamp(1, max)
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
pub fn wanted(b: &Buffer, visible: &[String]) -> Vec<String> {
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
    urls.into_iter().map(String::from).collect()
}

fn host(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_default()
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

fn clip(s: String, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s,
    }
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
    // An og:image can be relative to the page.
    let image = get(&[
        "og:image",
        "og:image:url",
        "og:image:secure_url",
        "twitter:image",
        "twitter:image:src",
    ])
    .and_then(|i| reqwest::Url::parse(url).ok()?.join(&i).ok())
    .map(|u| u.to_string());
    let video = get(&["og:type"]).is_some_and(|t| t.starts_with("video"))
        || get(&[
            "og:video",
            "og:video:url",
            "og:video:secure_url",
            "twitter:player",
        ])
        .is_some();
    Some(Card {
        site: clip(
            get(&["og:site_name"]).unwrap_or_else(|| host(url)),
            MAX_TITLE,
        ),
        title: clip(title, MAX_TITLE),
        text: clip(text, MAX_TEXT),
        author: get(&["article:author", "author", "twitter:creator"])
            .filter(|a| !a.starts_with("http"))
            .unwrap_or_default(),
        date: get(&["article:published_time", "og:published_time", "date"])
            .map(|d| d.chars().take(10).collect())
            .unwrap_or_default(),
        image,
        video,
        ..Card::default()
    })
}

// YouTube sends no og tags to a client without a consent cookie, so its oEmbed API gives the card
// when yt-dlp is missing.
fn is_youtube(url: &str) -> bool {
    matches!(
        host(url).as_str(),
        "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be"
    )
}

// yt-dlp gives the card and the stream of these sites.
pub fn is_video_site(url: &str) -> bool {
    is_youtube(url)
        || matches!(
            host(url).as_str(),
            "vimeo.com"
                | "player.vimeo.com"
                | "twitch.tv"
                | "clips.twitch.tv"
                | "streamable.com"
                | "dailymotion.com"
                | "v.redd.it"
                | "tiktok.com"
        )
}

#[derive(Deserialize)]
struct Oembed {
    title: String,
    #[serde(default)]
    author_name: String,
    #[serde(default)]
    thumbnail_url: Option<String>,
}

fn oembed_card(json: &[u8]) -> Result<Card> {
    let o: Oembed = serde_json::from_slice(json)?;
    Ok(Card {
        site: "YouTube".to_string(),
        title: o.title,
        author: o.author_name,
        image: o.thumbnail_url,
        video: true,
        ..Card::default()
    })
}

// The output of yt-dlp -j: https://github.com/yt-dlp/yt-dlp#output-template
pub fn ytdlp_card(json: &[u8]) -> Result<Card> {
    let v: serde_json::Value = serde_json::from_slice(json)?;
    let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    let date = s("upload_date");
    let date = if date.len() == 8 {
        format!("{}-{}-{}", &date[..4], &date[4..6], &date[6..])
    } else {
        String::new()
    };
    let text: String = s("description")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_TEXT)
        .collect();
    let site = match s("extractor_key").as_str() {
        "Youtube" => "YouTube".to_string(),
        k => k.to_string(),
    };
    let author = Some(s("channel"))
        .filter(|a| !a.is_empty())
        .unwrap_or_else(|| s("uploader"));
    if s("title").is_empty() {
        bail!("yt-dlp gave no title");
    }
    Ok(Card {
        site,
        title: s("title"),
        text,
        author,
        date,
        duration: v["duration"].as_f64().map(|d| d.round() as u64),
        views: v["view_count"].as_u64(),
        image: Some(s("thumbnail")).filter(|t| !t.is_empty()),
        video: true,
    })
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
        Some(png) => decode_pics(png, true).await.ok(),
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

async fn decode_pics(body: Vec<u8>, poster: bool) -> Result<Pics> {
    tokio::task::spawn_blocking(move || -> Result<Pics> {
        let full = shrink(decode_image(&body)?, MAX_VIEW);
        let side = if poster { POSTER_SIDE } else { MAX_SIDE };
        Ok(Pics {
            thumb: shrink(full.clone(), side),
            full,
        })
    })
    .await?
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
    decode_pics(body, poster).await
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

// A received image file, at most MAX_VIEW px, for the big view.
pub fn load_local(path: &std::path::Path) -> Option<DynamicImage> {
    Some(shrink(
        decode_image(&std::fs::read(path).ok()?).ok()?,
        MAX_VIEW,
    ))
}

fn shrink(img: DynamicImage, max: u32) -> DynamicImage {
    if img.width() > max || img.height() > max {
        img.thumbnail(max, max)
    } else {
        img
    }
}

pub async fn load(
    client: reqwest::Client,
    url: String,
    videos: bool,
    tx: UnboundedSender<Fetched>,
) {
    let res = fetch(&client, &url, videos).await;
    let _ = tx.send((url, res));
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn rounds_corners() {
        let img = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            100,
            60,
            image::Rgba([255, 255, 255, 255]),
        ));
        let out = round(&img, ratatui::style::Color::Rgb(0, 0, 0)).to_rgba8();
        assert_eq!(out.get_pixel(0, 0)[0], 0);
        assert_eq!(out.get_pixel(99, 59)[0], 0);
        assert_eq!(out.get_pixel(50, 0)[0], 255);
        assert_eq!(out.get_pixel(50, 30)[0], 255);
    }
    use crate::model::{Kind, Line};

    fn line(message: &str) -> Line {
        Line {
            time: 0,
            prefix: String::new(),
            nick: None,
            message: message.to_string(),
            urls: crate::proto::find_urls(message),
            paint: Vec::new(),
            kind: Kind::Msg,
            highlight: false,
            own: false,
            ..Default::default()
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
            cols: IMAGE_COLS,
            full: img,
            mini: None,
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
        let want = cache.want(wanted(&b, &visible));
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
        assert!(cache.get("u0").is_none());
        assert!(matches!(cache.get("u1"), Some(Preview::Image(..))));
        cache.wanted = (2..=33).map(|i| format!("u{i}")).collect();
        cache.insert("u33".into(), image());
        assert!(cache.get("u1").is_none());
        cache.wanted.insert("u34".into());
        cache.insert("u34".into(), image());
        assert!(matches!(cache.get("u2"), Some(Preview::Failed)));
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
        assert_eq!(c.author, "Daniel L.");
        assert!(c.video);
        assert!(oembed_card(b"Not Found").is_err());
    }

    #[test]
    fn counts_image_rows() {
        let font = FontSize {
            width: 10,
            height: 20,
        };
        assert_eq!(fit_rows(160, 90, font, IMAGE_COLS, IMAGE_ROWS), 5);
        assert_eq!(fit_rows(160, 160, font, IMAGE_COLS, IMAGE_ROWS), IMAGE_ROWS);
        assert_eq!(fit_rows(400, 100, font, IMAGE_COLS, IMAGE_ROWS), 3);
        assert_eq!(fit_rows(1, 1, font, IMAGE_COLS, IMAGE_ROWS), 1);
    }

    #[test]
    fn reads_deep_og_tags() {
        let html = r#"<meta property="og:title" content="Clip">
            <meta property="og:type" content="video.other">
            <meta property="og:image" content="/img/p.jpg">
            <meta name="author" content="Ann">
            <meta property="article:published_time" content="2026-12-18T10:00:00Z">"#;
        let c = parse_card(html, "https://ex.org/a/b").unwrap();
        assert_eq!(c.image.as_deref(), Some("https://ex.org/img/p.jpg"));
        assert!(c.video);
        assert_eq!(c.author, "Ann");
        assert_eq!(c.date, "2026-12-18");
    }

    #[test]
    fn reads_ytdlp_json() {
        let c = ytdlp_card(
            br#"{"title":"Orca","channel":"Daniel","duration":222.4,"view_count":12000,
                "upload_date":"20261218","description":"A  song\nabout whales",
                "thumbnail":"https://i.ytimg.com/vi/x/hq.jpg","extractor_key":"Youtube"}"#,
        )
        .unwrap();
        assert_eq!(c.site, "YouTube");
        assert_eq!(c.author, "Daniel");
        assert_eq!(c.duration, Some(222));
        assert_eq!(c.views, Some(12000));
        assert_eq!(c.date, "2026-12-18");
        assert_eq!(c.text, "A song about whales");
        assert!(c.video && c.image.is_some());
        assert!(ytdlp_card(b"{}").is_err());
        assert!(is_video_site("https://vimeo.com/1") && !is_video_site("https://ex.org/"));
    }

    #[test]
    fn evicts_card_thumbs() {
        let mut cache = Cache::default();
        let Preview::Image(th) = image() else {
            unreachable!()
        };
        let card = Preview::Card(Box::new(CardView {
            card: Card::default(),
            thumb: Some(*th),
            rows: IMAGE_ROWS,
        }));
        cache.wanted = (0..MAX_READY).map(|i| format!("u{i}")).collect();
        cache.wanted.insert("c".into());
        cache.insert("c".into(), card);
        for i in 0..MAX_READY {
            cache.insert(format!("u{i}"), image());
        }
        assert!(matches!(cache.get("c"), Some(Preview::Card(c)) if c.thumb.is_none()));
    }

    #[test]
    fn reads_host_after_userinfo() {
        assert_eq!(host("https://youtube.com:x@evil.example/"), "evil.example");
        assert!(!is_video_site("https://youtube.com:x@evil.example/"));
        assert_eq!(host("https://www.youtube.com/watch?v=1"), "youtube.com");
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

    #[test]
    fn keeps_unknown_entities() {
        assert_eq!(decode("a & b &copy; c&d;"), "a & b &copy; c&d;");
    }
}
