// Keeps the previews between two starts, one file for each link. Its first line is the card, or
// null for an image, and the rest is the picture.
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{DynamicImage, ImageEncoder};

use super::fetch::decode_pics;
use super::{Card, Fetch};

const MAX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);
const MAX_TOTAL: u64 = 500 * 1024 * 1024;

fn dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        });
    base.join("tjattui").join("previews")
}

// A link has a different preview when the previews of videos are off.
pub(super) fn path(url: &str, videos: bool) -> PathBuf {
    let hash = ring::digest::digest(&ring::digest::SHA256, format!("{videos} {url}").as_bytes());
    let name: String = hash.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    dir().join(name)
}

// Only the card of a link, without its picture.
pub fn kept_card(url: &str, videos: bool) -> Option<Card> {
    first_line(&path(url, videos))
}

fn first_line(path: &Path) -> Option<Card> {
    let mut line = String::new();
    BufReader::new(fs::File::open(path).ok()?)
        .read_line(&mut line)
        .ok()?;
    serde_json::from_str(&line).ok()?
}

pub(super) fn read(path: &Path) -> Option<Fetch> {
    let data = fs::read(path).ok()?;
    let end = data.iter().position(|&b| b == b'\n')?;
    let card: Option<Card> = serde_json::from_slice(&data[..end]).ok()?;
    let pics = match &data[end + 1..] {
        [] => None,
        body => Some(decode_pics(body, card.as_ref().is_some_and(|c| c.video)).ok()?),
    };
    match card {
        Some(card) => Some(Fetch::Card(card, pics)),
        None => pics.map(Fetch::Image),
    }
}

pub(super) fn write(path: &Path, preview: &Fetch) -> Result<()> {
    let (card, pics) = match preview {
        Fetch::Image(p) => (None, Some(p)),
        // The picture did not load, so the next start tries again.
        Fetch::Card(c, None) if c.image.is_some() || c.video => return Ok(()),
        Fetch::Card(c, p) => (Some(c), p.as_ref()),
        Fetch::Other => return Ok(()),
    };
    let mut data = serde_json::to_vec(&card)?;
    data.push(b'\n');
    if let Some(p) = pics {
        encode(&p.full, &mut data)?;
    }
    let dir = path.parent().context("no folder")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    // A new file and a rename, so a second client never reads half a file.
    let tmp = path.with_extension(std::process::id().to_string());
    fs::File::create(&tmp)?.write_all(&data)?;
    fs::rename(tmp, path)?;
    Ok(())
}

// JPEG is small, but it has no transparent pixels.
fn encode(img: &DynamicImage, out: &mut Vec<u8>) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    if img.color().has_alpha() {
        let kind = image::ExtendedColorType::Rgba8;
        PngEncoder::new(out).write_image(&img.to_rgba8(), w, h, kind)?;
    } else {
        let kind = image::ExtendedColorType::Rgb8;
        JpegEncoder::new_with_quality(out, 90).write_image(&img.to_rgb8(), w, h, kind)?;
    }
    Ok(())
}

// Deletes the old previews, and the oldest ones when all together are too large.
pub fn prune() {
    prune_dir(&dir(), MAX_AGE, MAX_TOTAL);
}

fn prune_dir(dir: &Path, max_age: Duration, max_total: u64) {
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok().filter(|m| m.is_file())?;
            let age = m.modified().ok()?.elapsed().unwrap_or_default();
            Some((age, m.len(), e.path()))
        })
        .collect();
    files.sort();
    let mut total = 0;
    for (age, len, path) in files {
        total += len;
        if age > max_age || total > max_total {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::Pics;

    fn pics(img: DynamicImage) -> Pics {
        Pics {
            thumb: img.clone(),
            full: img,
        }
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tjattui-{name}-{}", std::process::id()))
    }

    #[test]
    fn keeps_previews_between_starts() {
        let dir = temp("disk");
        let file = dir.join("a");
        assert!(read(&file).is_none());

        // A transparent image keeps its pixels.
        let clear = DynamicImage::new_rgba8(20, 10);
        write(&file, &Fetch::Image(pics(clear.clone()))).unwrap();
        let Some(Fetch::Image(p)) = read(&file) else {
            panic!("an image comes back")
        };
        assert_eq!(p.full.to_rgba8(), clear.to_rgba8());

        // A video keeps a larger poster than the thumbnail of a page.
        let card = Card {
            title: "two\nlines".into(),
            video: true,
            views: Some(3),
            ..Card::default()
        };
        let big = DynamicImage::new_rgb8(1000, 500);
        write(&file, &Fetch::Card(card.clone(), Some(pics(big)))).unwrap();
        let Some(Fetch::Card(c, Some(p))) = read(&file) else {
            panic!("a card comes back")
        };
        assert_eq!(c, card);
        assert_eq!(first_line(&file), Some(card));
        assert_eq!((p.full.width(), p.thumb.width()), (1000, 480));

        let text = Card::default();
        write(&file, &Fetch::Card(text.clone(), None)).unwrap();
        assert!(matches!(read(&file), Some(Fetch::Card(c, None)) if c == text));

        // A broken file loads again from the site.
        fs::write(&file, "null\nnot a picture").unwrap();
        assert!(read(&file).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_card_with_a_lost_picture_loads_again() {
        let file = temp("lost").join("a");
        let card = Card {
            image: Some("https://a.example/i.png".into()),
            ..Card::default()
        };
        write(&file, &Fetch::Card(card, None)).unwrap();
        write(&file, &Fetch::Other).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn prunes_the_old_and_the_large() {
        let dir = temp("prune");
        fs::create_dir_all(&dir).unwrap();
        let now = std::time::SystemTime::now();
        for (name, hours) in [("new", 1), ("mid", 2), ("last", 3), ("old", 800)] {
            let f = fs::File::create(dir.join(name)).unwrap();
            f.set_len(10).unwrap();
            f.set_modified(now - Duration::from_secs(hours * 3600))
                .unwrap();
        }
        let left = || {
            let mut names: Vec<_> = fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        prune_dir(&dir, MAX_AGE, 100);
        assert_eq!(left(), ["last", "mid", "new"]);
        prune_dir(&dir, MAX_AGE, 20);
        assert_eq!(left(), ["mid", "new"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_link_has_its_own_file() {
        assert_eq!(
            path("https://a.example", true),
            path("https://a.example", true)
        );
        assert_ne!(
            path("https://a.example", true),
            path("https://a.example", false)
        );
        assert_ne!(
            path("https://a.example", true),
            path("https://b.example", true)
        );
    }
}
