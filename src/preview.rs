use std::collections::{HashMap, VecDeque};

use anyhow::{Result, bail};
use image::DynamicImage;
use ratatui_image::protocol::StatefulProtocol;
use reqwest::header::CONTENT_TYPE;
use tokio::sync::mpsc::UnboundedSender;

use crate::model::Buffer;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_SIDE: u32 = 512;
const MAX_READY: usize = 32;
const PER_BUFFER: usize = 10;

pub type Fetched = (String, Result<Option<DynamicImage>>);

pub enum Preview {
    Loading,
    NotImage,
    Failed,
    Ready(Box<StatefulProtocol>),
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
        if matches!(p, Preview::Ready(_)) {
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

pub fn is_image(content_type: &str) -> bool {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .starts_with("image/")
}

fn newest_urls(b: &Buffer) -> impl Iterator<Item = &str> {
    b.lines
        .iter()
        .rev()
        .flat_map(|l| l.urls.iter().rev().map(move |r| &l.message[r.clone()]))
}

pub fn wanted(b: &Buffer, cache: &Cache) -> Vec<String> {
    let mut urls: Vec<&str> = Vec::new();
    for u in newest_urls(b) {
        if urls.len() == PER_BUFFER {
            break;
        }
        if !urls.contains(&u) {
            urls.push(u);
        }
    }
    urls.into_iter()
        .filter(|u| !cache.contains(u))
        .map(String::from)
        .collect()
}

pub fn newest_ready<'a>(b: &'a Buffer, cache: &Cache) -> Option<&'a str> {
    newest_urls(b).find(|u| matches!(cache.get(u), Some(Preview::Ready(_))))
}

async fn fetch(client: &reqwest::Client, url: &str) -> Result<Option<DynamicImage>> {
    let mut resp = client.get(url).send().await?.error_for_status()?;
    let ct = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !is_image(ct) {
        return Ok(None);
    }
    if resp.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
        bail!("image is larger than {MAX_BYTES} bytes");
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > MAX_BYTES {
            bail!("image is larger than {MAX_BYTES} bytes");
        }
    }
    let img = tokio::task::spawn_blocking(move || -> Result<DynamicImage> {
        let img = image::load_from_memory(&body)?;
        Ok(if img.width() > MAX_SIDE || img.height() > MAX_SIDE {
            img.thumbnail(MAX_SIDE, MAX_SIDE)
        } else {
            img
        })
    })
    .await??;
    Ok(Some(img))
}

pub fn spawn(client: reqwest::Client, url: String, tx: UnboundedSender<Fetched>) {
    tokio::spawn(async move {
        let res = fetch(&client, &url).await;
        let _ = tx.send((url, res));
    });
}

#[cfg(test)]
mod tests {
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

    fn buffer(messages: &[&str]) -> Buffer {
        Buffer {
            lines: messages.iter().map(|m| line(m)).collect(),
            ..Buffer::default()
        }
    }

    fn ready() -> Preview {
        Preview::Ready(Box::new(
            Picker::halfblocks().new_resize_protocol(DynamicImage::new_rgba8(1, 1)),
        ))
    }

    #[test]
    fn detects_images() {
        assert!(is_image("image/png"));
        assert!(is_image("IMAGE/JPEG; charset=x"));
        assert!(!is_image("text/html"));
        assert!(!is_image(""));
    }

    #[test]
    fn wants_newest_uncached() {
        let mut msgs: Vec<String> = (0..12).map(|i| format!("http://h/{i}.png")).collect();
        msgs.push("again http://h/11.png and http://h/a.png".to_string());
        let b = buffer(&msgs.iter().map(String::as_str).collect::<Vec<_>>());
        let mut cache = Cache::default();
        cache.insert("http://h/10.png".to_string(), Preview::Loading);
        let want = wanted(&b, &cache);
        let expect: Vec<String> = ["a", "11", "9", "8", "7", "6", "5", "4", "3"]
            .iter()
            .map(|n| format!("http://h/{n}.png"))
            .collect();
        assert_eq!(want, expect);
    }

    #[test]
    fn picks_newest_ready() {
        let b = buffer(&["http://h/1.png", "http://h/2.png http://h/3.png"]);
        let mut cache = Cache::default();
        assert_eq!(newest_ready(&b, &cache), None);
        cache.insert("http://h/1.png".to_string(), ready());
        cache.insert("http://h/2.png".to_string(), ready());
        cache.insert("http://h/3.png".to_string(), Preview::NotImage);
        assert_eq!(newest_ready(&b, &cache), Some("http://h/2.png"));
    }

    #[test]
    fn keeps_32_images() {
        let mut cache = Cache::default();
        for i in 0..=MAX_READY {
            cache.insert(format!("u{i}"), ready());
        }
        assert!(matches!(cache.get("u0"), Some(Preview::Failed)));
        assert!(matches!(cache.get("u1"), Some(Preview::Ready(_))));
        assert!(matches!(cache.get("u32"), Some(Preview::Ready(_))));
        assert_eq!(cache.ready.len(), MAX_READY);
    }
}
