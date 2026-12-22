use std::collections::{HashMap, HashSet, VecDeque};

use anyhow::Result;
use image::DynamicImage;
use ratatui_image::protocol::StatefulProtocol;

use crate::model::Buffer;

mod card;
mod disk;
mod fetch;
mod pixels;

pub use card::is_video_site;
pub use disk::{kept_card, prune};
pub use fetch::{MEDIA_FORMATS, MEDIA_PROTOCOLS, client, load, media_proxy};
pub use pixels::{Mini, TILE_COLS, fit_rows, identicon, image_thumb, make_thumb, tile};

const MAX_READY: usize = 32;
const PER_BUFFER: usize = 30;
const MAX_CARDS: usize = 2000;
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

#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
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

    // The small copy of the thumbnail.
    pub fn mini(&self) -> Option<&Mini> {
        self.thumb()?.mini.as_ref()
    }

    pub fn mini_mut(&mut self) -> Option<&mut Mini> {
        self.thumb_mut()?.mini.as_mut()
    }

    pub fn thumb_mut(&mut self) -> Option<&mut Thumb> {
        match self {
            Preview::Image(t) => Some(t),
            Preview::Card(c) => c.thumb.as_mut(),
            _ => None,
        }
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

fn newest_urls(b: &Buffer) -> impl Iterator<Item = &str> {
    b.lines.iter().rev().flat_map(|l| l.links().rev())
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

#[cfg(test)]
pub mod tests {
    use super::*;
    use ratatui_image::picker::Picker;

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
}
