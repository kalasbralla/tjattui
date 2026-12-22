// Reads a card from the og tags of a page, from oEmbed and from yt-dlp.
use anyhow::{Result, bail};
use serde::Deserialize;

use super::Card;

const MAX_TITLE: usize = 200;
const MAX_TEXT: usize = 400;

pub(super) fn host(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_default()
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
pub(super) fn is_youtube(url: &str) -> bool {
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

pub(super) fn oembed_card(json: &[u8]) -> Result<Card> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn reads_host_after_userinfo() {
        assert_eq!(host("https://youtube.com:x@evil.example/"), "evil.example");
        assert!(!is_video_site("https://youtube.com:x@evil.example/"));
        assert_eq!(host("https://www.youtube.com/watch?v=1"), "youtube.com");
    }

    #[test]
    fn keeps_unknown_entities() {
        assert_eq!(decode("a & b &copy; c&d;"), "a & b &copy; c&d;");
    }
}
