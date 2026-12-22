use std::sync::atomic::{AtomicBool, Ordering};

// Font Awesome 4 glyphs of Nerd Fonts (https://www.nerdfonts.com/cheat-sheet, nf-fa-*), and a
// plain glyph for a font without them. [ui] icons picks the set.
static NERD: AtomicBool = AtomicBool::new(true);

pub fn set_nerd(on: bool) {
    NERD.store(on, Ordering::Relaxed);
}

pub fn nerd() -> bool {
    NERD.load(Ordering::Relaxed)
}

fn pick(nerd: &'static str, plain: &'static str) -> &'static str {
    if NERD.load(Ordering::Relaxed) {
        nerd
    } else {
        plain
    }
}

pub fn channel() -> &'static str {
    pick("\u{f292}", "#")
}

pub fn server() -> &'static str {
    pick("\u{f233}", "◦")
}

pub fn image() -> &'static str {
    pick("\u{f03e}", "▣")
}

pub fn link() -> &'static str {
    pick("\u{f0c1}", "↗")
}

pub fn at() -> &'static str {
    pick("\u{f1fa}", "@")
}

pub fn mail() -> &'static str {
    pick("\u{f0e0}", "✉")
}

// The prompt of the input when the nick column is narrow.
pub fn talk() -> &'static str {
    pick("\u{f086}", "»")
}

pub fn users() -> &'static str {
    pick("\u{f0c0}", "☰")
}

pub fn stats() -> &'static str {
    pick("\u{f080}", "▤")
}

// The mark before a nick: each theme has its own.
pub fn nick(theme: &str) -> &'static str {
    match theme {
        "tjattis" | "bubblegum" => pick("\u{f004}", "♥"),
        "sakura" | "rose-pine" => pick("\u{f06c}", "✿"),
        "neonwire" | "ghostmesh" | "datahaven" | "koinull" | "synapse" => pick("\u{f21b}", "◈"),
        "nord" => pick("\u{f2dc}", "❄"),
        "gruvbox" => pick("\u{f0eb}", "◆"),
        "dracula" => pick("\u{f186}", "✦"),
        _ => pick("\u{f2bd}", "●"),
    }
}

// The icon of a site, by its host.
pub fn site(url: &str, video: bool) -> &'static str {
    let host = url
        .split_once("://")
        .map_or(url, |(_, r)| r)
        .split('/')
        .next()
        .unwrap_or("");
    let has = |s: &str| host == s || host.ends_with(&format!(".{s}"));
    if has("youtube.com") || has("youtu.be") {
        pick("\u{f167}", "▶")
    } else if has("github.com") {
        pick("\u{f09b}", "↗")
    } else if has("reddit.com") {
        pick("\u{f1a1}", "↗")
    } else if has("twitter.com") || has("x.com") {
        pick("\u{f099}", "↗")
    } else if has("wikipedia.org") {
        pick("\u{f266}", "↗")
    } else if has("spotify.com") {
        pick("\u{f1bc}", "♫")
    } else if has("soundcloud.com") {
        pick("\u{f1be}", "♫")
    } else if has("twitch.tv") {
        pick("\u{f1e8}", "▶")
    } else if has("vimeo.com") {
        pick("\u{f27d}", "▶")
    } else if video {
        pick("\u{f04b}", "▶")
    } else {
        pick("\u{f0ac}", "↗")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_site_icons() {
        assert_eq!(site("https://www.youtube.com/watch?v=x", true), "\u{f167}");
        assert_eq!(site("https://en.wikipedia.org/wiki/X", false), "\u{f266}");
        assert_eq!(site("https://notgithub.com/x", false), "\u{f0ac}");
    }
}
