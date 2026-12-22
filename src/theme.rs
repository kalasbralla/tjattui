use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use ratatui::style::Color;
use serde::Deserialize;

// Token names follow local.theme.color in the nixos repo (docs/THEMING.md).
#[derive(Debug, Clone)]
pub struct Theme {
    pub name: String,
    pub glyph: &'static str,
    pub bg: Color,
    pub surface: Color,
    pub overlay: Color,
    pub subtle: Color,
    pub muted: Color,
    pub fg: Color,
    pub bright: Color,
    pub error: Color,
    pub warning: Color,
    pub success: Color,
    pub accent: Color,
    pub accent2: Color,
    // Empty: each nick gets a hue from its hash, with the saturation and lightness of accent.
    pub nicks: Vec<Color>,
    // Made from the tokens by finish().
    pub dim: Color,
    pub soft: Color,
    pub line: Color,
    pub own: Color,
    pub mention: Color,
    pub card: Color,
    pub light: bool,
    // How a nick looks in the chat.
    pub nick_look: NickLook,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NickLook {
    // Bold in its color.
    Bold,
    // On a soft pill of its color.
    Pill,
    // Bold and underlined.
    Underline,
    // Between ‹ and ›.
    Brackets,
}

impl NickLook {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "bold" => Self::Bold,
            "pill" => Self::Pill,
            "underline" => Self::Underline,
            "brackets" => Self::Brackets,
            _ => return None,
        })
    }

    // The look of each built-in theme.
    fn of(theme: &str) -> Self {
        match theme {
            "tjattis" | "bubblegum" | "sakura" | "rose-pine" | "tokyo-night" | "synapse" => {
                Self::Pill
            }
            "neonwire" | "dracula" | "datahaven" => Self::Underline,
            "ghostmesh" | "koinull" | "gruvbox" => Self::Brackets,
            _ => Self::Bold,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeConfig {
    bg: Option<String>,
    surface: Option<String>,
    overlay: Option<String>,
    subtle: Option<String>,
    muted: Option<String>,
    fg: Option<String>,
    bright: Option<String>,
    error: Option<String>,
    warning: Option<String>,
    success: Option<String>,
    accent: Option<String>,
    accent2: Option<String>,
    nicks: Option<Vec<String>>,
    // bold, pill, underline or brackets.
    nick_look: Option<String>,
}

const fn rgb(v: u32) -> Color {
    Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

struct Spec {
    name: &'static str,
    glyph: &'static str,
    // bg surface overlay subtle muted fg bright error warning success accent accent2
    c: [u32; 12],
    nicks: &'static [u32],
}

// Palettes from the upstream specs: catppuccin.com/palette, github.com/folke/tokyonight.nvim,
// rosepinetheme.com/palette, github.com/morhetz/gruvbox, nordtheme.com, draculatheme.com/spec,
// and grafana/packages/grafana-data/src/themes/createColors.ts. sakura and bubblegum are ours.
const SPECS: &[Spec] = &[
    // The default: a cute neon night with hearts, hot pink and cyber cyan. Ours.
    Spec {
        name: "tjattis",
        glyph: "♥",
        c: [
            0x160a24, 0x0f0618, 0x2a1640, 0x5c3d7a, 0xa787c4, 0xffe3f6, 0xffffff, 0xff4d6d,
            0xffe066, 0x6dffb0, 0xff4fa3, 0x3ef0ff,
        ],
        nicks: &[
            0xff4fa3, 0x3ef0ff, 0xc792ff, 0x6dffb0, 0xffe066, 0xff8fd1, 0x7ab8ff, 0xffa36b,
            0xb3ffec, 0xff6bd5,
        ],
    },
    Spec {
        name: "catppuccin-macchiato",
        glyph: "✦",
        c: [
            0x24273a, 0x1e2030, 0x363a4f, 0x6e738d, 0xa5adcb, 0xcad3f5, 0xf4dbd6, 0xed8796,
            0xeed49f, 0xa6da95, 0x8aadf4, 0xc6a0f6,
        ],
        nicks: &[
            0xf4dbd6, 0xf0c6c6, 0xf5bde6, 0xc6a0f6, 0xed8796, 0xee99a0, 0xf5a97f, 0xeed49f,
            0xa6da95, 0x8bd5ca, 0x91d7e3, 0x7dc4e4, 0x8aadf4, 0xb7bdf8,
        ],
    },
    Spec {
        name: "catppuccin-mocha",
        glyph: "✦",
        c: [
            0x1e1e2e, 0x181825, 0x313244, 0x6c7086, 0xa6adc8, 0xcdd6f4, 0xf5e0dc, 0xf38ba8,
            0xf9e2af, 0xa6e3a1, 0x89b4fa, 0xcba6f7,
        ],
        nicks: &[
            0xf5e0dc, 0xf2cdcd, 0xf5c2e7, 0xcba6f7, 0xf38ba8, 0xeba0ac, 0xfab387, 0xf9e2af,
            0xa6e3a1, 0x94e2d5, 0x89dceb, 0x74c7ec, 0x89b4fa, 0xb4befe,
        ],
    },
    Spec {
        name: "catppuccin-latte",
        glyph: "✦",
        c: [
            0xeff1f5, 0xe6e9ef, 0xccd0da, 0x9ca0b0, 0x6c6f85, 0x4c4f69, 0x1e2030, 0xd20f39,
            0xdf8e1d, 0x40a02b, 0x1e66f5, 0x8839ef,
        ],
        nicks: &[
            0xdc8a78, 0xdd7878, 0xea76cb, 0x8839ef, 0xd20f39, 0xe64553, 0xfe640b, 0xdf8e1d,
            0x40a02b, 0x179299, 0x04a5e5, 0x209fb5, 0x1e66f5, 0x7287fd,
        ],
    },
    Spec {
        name: "sakura",
        glyph: "✿",
        c: [
            0xfff0f5, 0xffe2ed, 0xffcfe1, 0xc995ad, 0x9c6b84, 0x5a3048, 0x3d1a2e, 0xe0457b,
            0xd9822b, 0x3f9f6f, 0xe75480, 0xa065d0,
        ],
        nicks: &[
            0xe75480, 0xd65db1, 0xa065d0, 0x7b7fe0, 0x3c96c4, 0x2fa38c, 0x5e9e3c, 0xd9822b,
            0xe0607e, 0xc0577f, 0x8e6bd8, 0xd6487a,
        ],
    },
    Spec {
        name: "bubblegum",
        glyph: "♥",
        c: [
            0x2b1b2e, 0x21142a, 0x3d2742, 0x7a5a80, 0xb48fb8, 0xf6dff0, 0xfff5fb, 0xff6b8b,
            0xffc56e, 0x8fe3b0, 0xff79c6, 0xc3a6ff,
        ],
        nicks: &[
            0xff79c6, 0xff9ec7, 0xc3a6ff, 0x9ad1ff, 0x8fe3b0, 0xffc56e, 0xffb38a, 0xf7a8ff,
            0x7ee0e0, 0xff8fa3, 0xd6b4ff, 0xffd6e8,
        ],
    },
    // Five cyberspace themes, ours.
    Spec {
        name: "neonwire",
        glyph: "⌁",
        c: [
            0x0d0b1a, 0x08061a, 0x1c1836, 0x4b4670, 0x8a84b8, 0xe6e1ff, 0xffffff, 0xff3c6e,
            0xffd23c, 0x3cffb4, 0x00e5ff, 0xff2bd6,
        ],
        nicks: &[
            0x00e5ff, 0xff2bd6, 0x3cffb4, 0xffd23c, 0x9d7bff, 0xff6b3c, 0x5cffef, 0xff7ad9,
            0xb8ff3c, 0x7aa8ff,
        ],
    },
    Spec {
        name: "ghostmesh",
        glyph: "◈",
        c: [
            0x050c07, 0x020603, 0x0f2116, 0x2f5a3d, 0x5f9a70, 0xa8f5bd, 0xe0ffe8, 0xff5f56,
            0xe8d44d, 0x4dff88, 0x39ff7a, 0x9dffb8,
        ],
        nicks: &[
            0x39ff7a, 0x9dffb8, 0x4de8ff, 0xe8d44d, 0x7affd4, 0xc4ff4d, 0x4dffc3, 0xb8f5a8,
        ],
    },
    Spec {
        name: "datahaven",
        glyph: "▲",
        c: [
            0x1a1030, 0x140c26, 0x2a1d48, 0x5a4a80, 0x9b8cc4, 0xf0e6ff, 0xffffff, 0xff6b9d,
            0xffcc66, 0x7dffcf, 0xff71ce, 0x01cdfe,
        ],
        nicks: &[
            0xff71ce, 0x01cdfe, 0x05ffa1, 0xb967ff, 0xfffb96, 0xff9e7a, 0x7ae0ff, 0xd9a6ff,
        ],
    },
    Spec {
        name: "koinull",
        glyph: "◉",
        c: [
            0x120c02, 0x0b0701, 0x2a1c06, 0x5c4417, 0xa07a35, 0xffcc66, 0xffe9b3, 0xff5a36,
            0xffb000, 0xc8e65a, 0xffb000, 0xff7a1a,
        ],
        nicks: &[
            0xffb000, 0xff7a1a, 0xffd480, 0xe6a23c, 0xc8e65a, 0xff9a5c, 0xffe066,
        ],
    },
    Spec {
        name: "synapse",
        glyph: "✶",
        c: [
            0x0a1220, 0x060c16, 0x16243a, 0x3b5170, 0x7d93b5, 0xd6e4ff, 0xffffff, 0xff5c7a,
            0xffd166, 0x5ef2c6, 0x5cc8ff, 0xa78bfa,
        ],
        nicks: &[
            0x5cc8ff, 0xa78bfa, 0x5ef2c6, 0xffd166, 0xff8fab, 0x8fb8ff, 0x7ee8ff, 0xc9b6ff,
        ],
    },
    Spec {
        name: "tokyo-night",
        glyph: "◆",
        c: [
            0x1a1b26, 0x16161e, 0x292e42, 0x565f89, 0xa9b1d6, 0xc0caf5, 0xffffff, 0xf7768e,
            0xe0af68, 0x9ece6a, 0x7aa2f7, 0xbb9af7,
        ],
        nicks: &[
            0x7aa2f7, 0x7dcfff, 0xbb9af7, 0x9d7cd8, 0xff9e64, 0xe0af68, 0x9ece6a, 0x1abc9c,
            0xf7768e, 0x73daca, 0x2ac3de,
        ],
    },
    Spec {
        name: "rose-pine",
        glyph: "❀",
        c: [
            0x191724, 0x1f1d2e, 0x26233a, 0x6e6a86, 0x908caa, 0xe0def4, 0xffffff, 0xeb6f92,
            0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba,
        ],
        nicks: &[0xeb6f92, 0xf6c177, 0xebbcba, 0x31748f, 0x9ccfd8, 0xc4a7e7],
    },
    Spec {
        name: "gruvbox",
        glyph: "◆",
        c: [
            0x282828, 0x1d2021, 0x3c3836, 0x7c6f64, 0xa89984, 0xebdbb2, 0xfbf1c7, 0xfb4934,
            0xfabd2f, 0xb8bb26, 0x83a598, 0xd3869b,
        ],
        nicks: &[
            0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xfe8019,
        ],
    },
    Spec {
        name: "nord",
        glyph: "❄",
        c: [
            0x2e3440, 0x272c36, 0x3b4252, 0x4c566a, 0xd8dee9, 0xe5e9f0, 0xeceff4, 0xbf616a,
            0xebcb8b, 0xa3be8c, 0x88c0d0, 0xb48ead,
        ],
        nicks: &[
            0x8fbcbb, 0x88c0d0, 0x81a1c1, 0x5e81ac, 0xbf616a, 0xd08770, 0xebcb8b, 0xa3be8c,
            0xb48ead,
        ],
    },
    Spec {
        name: "dracula",
        glyph: "✦",
        c: [
            0x282a36, 0x21222c, 0x44475a, 0x6272a4, 0xbfbfbf, 0xf8f8f2, 0xffffff, 0xff5555,
            0xf1fa8c, 0x50fa7b, 0xbd93f9, 0xff79c6,
        ],
        nicks: &[
            0x8be9fd, 0x50fa7b, 0xffb86c, 0xff79c6, 0xbd93f9, 0xff5555, 0xf1fa8c,
        ],
    },
    Spec {
        name: "grafana",
        glyph: "•",
        c: [
            0x181b1f, 0x111217, 0x22252b, 0x5c5f68, 0x8d8d9a, 0xccccdc, 0xffffff, 0xf2495c,
            0xff9830, 0x73bf69, 0x6e9fff, 0xb877d9,
        ],
        // Same nick palette as the mombot word cloud (mombot grafana/common.py).
        nicks: &[
            0x73bf69, 0xf2cc0c, 0x8ab8ff, 0xff780a, 0xf2495c, 0x5794f2, 0xb877d9, 0xfade2a,
            0x56a64b, 0xff9830,
        ],
    },
];

impl Spec {
    fn theme(&self) -> Theme {
        let c = self.c.map(rgb);
        Theme {
            name: self.name.to_string(),
            glyph: self.glyph,
            bg: c[0],
            surface: c[1],
            overlay: c[2],
            subtle: c[3],
            muted: c[4],
            fg: c[5],
            bright: c[6],
            error: c[7],
            warning: c[8],
            success: c[9],
            accent: c[10],
            accent2: c[11],
            nicks: self.nicks.iter().map(|&v| rgb(v)).collect(),
            dim: c[0],
            soft: c[0],
            line: c[0],
            own: c[0],
            mention: c[0],
            card: c[0],
            light: false,
            nick_look: NickLook::of(self.name),
        }
        .finish()
    }
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    match (a, b) {
        (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) => {
            let m = |x: u8, y: u8| (x as f32 * t + y as f32 * (1.0 - t)).round() as u8;
            Color::Rgb(m(r1, r2), m(g1, g2), m(b1, b2))
        }
        _ => a,
    }
}

fn luma(c: Color) -> f32 {
    match c {
        Color::Rgb(r, g, b) => (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0,
        _ => 0.0,
    }
}

// WCAG 2 contrast ratio, https://www.w3.org/TR/WCAG21/#dfn-contrast-ratio
pub fn contrast(a: Color, b: Color) -> f32 {
    let lum = |c: Color| {
        let Color::Rgb(r, g, b) = c else { return 0.0 };
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn hsl(c: Color) -> (f32, f32, f32) {
    let Color::Rgb(r, g, b) = c else {
        return (0.0, 0.0, 0.5);
    };
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if max == min {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> Color {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let v = |n: f32| ((n + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color::Rgb(v(r), v(g), v(b))
}

fn hex(s: &str) -> Result<Color> {
    let h = s.trim_start_matches('#');
    if h.len() != 6 {
        bail!("color {s:?} is not 6 hex digits");
    }
    Ok(rgb(
        u32::from_str_radix(h, 16).with_context(|| format!("color {s:?} is not hex"))?
    ))
}

impl Theme {
    fn finish(mut self) -> Self {
        self.light = luma(self.bg) > 0.5;
        let reads = |c: &Color| contrast(*c, self.bg) >= 3.0;
        self.dim = (0..=9)
            .map(|i| mix(self.fg, self.bg, 0.55 + 0.05 * i as f32))
            .find(reads)
            .unwrap_or(self.fg);
        if self.light {
            let darker = |i| mix(self.fg, self.warning, 0.05 * i as f32);
            self.warning = (0..=20).map(darker).find(reads).unwrap_or(self.fg);
        }
        self.soft = mix(self.fg, self.bg, 0.78);
        self.line = mix(self.fg, self.bg, if self.light { 0.2 } else { 0.16 });
        self.own = mix(self.accent, self.bg, 0.1);
        self.mention = mix(self.warning, self.bg, 0.16);
        self.card = mix(self.accent2, self.bg, 0.07);
        self
    }

    // The [theme] table of the config. Missing tokens come from grafana.
    pub fn from_config(c: ThemeConfig) -> Result<Self> {
        let mut t = SPECS.last().unwrap().theme();
        t.name = "nixos".to_string();
        t.nick_look = NickLook::Pill;
        t.glyph = "✦";
        for (slot, value) in [
            (&mut t.bg, &c.bg),
            (&mut t.surface, &c.surface),
            (&mut t.overlay, &c.overlay),
            (&mut t.subtle, &c.subtle),
            (&mut t.muted, &c.muted),
            (&mut t.fg, &c.fg),
            (&mut t.bright, &c.bright),
            (&mut t.error, &c.error),
            (&mut t.warning, &c.warning),
            (&mut t.success, &c.success),
            (&mut t.accent, &c.accent),
            (&mut t.accent2, &c.accent2),
        ] {
            if let Some(v) = value {
                *slot = hex(v)?;
            }
        }
        if let Some(v) = &c.nick_look {
            t.nick_look = NickLook::parse(v).with_context(|| {
                format!("nick_look {v:?} is not bold, pill, underline or brackets")
            })?;
        }
        t.nicks = match &c.nicks {
            Some(n) => n.iter().map(|s| hex(s)).collect::<Result<_>>()?,
            None => Vec::new(),
        };
        Ok(t.finish())
    }

    // A nick color moves toward the text color until it reads on bg with a ratio of 4.5.
    pub fn nick(&self, nick: &str) -> Color {
        self.readable(self.nick_hue(nick))
    }

    // A color for each nick of a buffer, each one of its own: a free entry of the palette, else a
    // new hue at the golden angle. Colors near the accents and warning are left out, as the
    // header, the footer and the mentions use them.
    // A nick that has a color in old keeps it.
    pub fn assign(
        &self,
        names: &[String],
        old: &std::collections::HashMap<String, Color>,
    ) -> std::collections::HashMap<String, Color> {
        let hash = |s: &str| {
            s.bytes()
                .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32))
        };
        let near = |a: Color, b: Color| {
            let (ha, sa, la) = hsl(a);
            let (hb, _, lb) = hsl(b);
            let d = (ha - hb).abs();
            sa > 0.15 && d.min(360.0 - d) < 16.0 && (la - lb).abs() < 0.25
        };
        let avoid = [self.accent, self.accent2, self.warning];
        let mut pool: Vec<Color> = self
            .nicks
            .iter()
            .copied()
            .filter(|c| !avoid.iter().any(|a| near(*c, *a)))
            .collect();
        if pool.len() < 3 {
            pool = self.nicks.clone();
        }
        let mut names: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
        names.sort_by_key(|n| (hash(n), n.clone()));
        names.dedup();
        let mut out: std::collections::HashMap<String, Color> = names
            .iter()
            .filter_map(|n| Some((n.clone(), *old.get(n)?)))
            .collect();
        names.retain(|n| !out.contains_key(n));
        let mut used: Vec<Color> = out.values().copied().collect();
        let (_, s, l) = hsl(self.accent);
        let l = if self.light {
            l.clamp(0.35, 0.45)
        } else {
            l.clamp(0.62, 0.75)
        };
        for n in names {
            let h = hash(&n);
            let free = (0..pool.len())
                .map(|k| self.readable(pool[(h as usize + k) % pool.len()]))
                .find(|c| !used.contains(c));
            let hue = |k: usize| {
                self.readable(from_hsl(
                    (h as f32 + k as f32 * 137.5) % 360.0,
                    s.max(0.55),
                    l,
                ))
            };
            let c = free
                .or_else(|| {
                    (0..24)
                        .map(hue)
                        .find(|c| !used.iter().chain(&avoid).any(|u| near(*c, *u)))
                })
                .or_else(|| (0..720).map(hue).find(|c| !used.contains(c)))
                .unwrap_or(self.fg);
            used.push(c);
            out.insert(n, c);
        }
        out
    }

    fn readable(&self, c: Color) -> Color {
        (0..=10)
            .map(|i| mix(self.bright, c, i as f32 / 10.0))
            .find(|&m| contrast(m, self.bg) >= 4.5)
            .unwrap_or(self.bright)
    }

    fn nick_hue(&self, nick: &str) -> Color {
        let h = nick
            .to_lowercase()
            .bytes()
            .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        if !self.nicks.is_empty() {
            return self.nicks[h as usize % self.nicks.len()];
        }
        let (_, s, l) = hsl(self.accent);
        let l = if self.light {
            l.clamp(0.35, 0.45)
        } else {
            l.clamp(0.65, 0.78)
        };
        from_hsl((h % 360) as f32, s.max(0.55), l)
    }
}

static THEMES: OnceLock<Vec<Theme>> = OnceLock::new();
static CURRENT: AtomicUsize = AtomicUsize::new(0);

// The theme of the config comes first. pick is the name saved in [ui] theme, else tjattis.
pub fn init(config: Option<Theme>, pick: Option<&str>) {
    let all: Vec<Theme> = config
        .into_iter()
        .chain(SPECS.iter().map(Spec::theme))
        .collect();
    let i = all
        .iter()
        .position(|t| t.name == pick.unwrap_or("tjattis"))
        .unwrap_or(0);
    let _ = THEMES.set(all);
    CURRENT.store(i, Ordering::Relaxed);
}

pub fn all() -> &'static [Theme] {
    THEMES.get_or_init(|| SPECS.iter().map(Spec::theme).collect())
}

pub fn index() -> usize {
    CURRENT.load(Ordering::Relaxed)
}

pub fn position(name: &str) -> Option<usize> {
    all().iter().position(|t| t.name == name)
}

// Another theme than the current one. The clock is random enough for this.
pub fn random_other() -> usize {
    let n = all().len();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() as usize);
    let i = now % n;
    if i == index() { (i + 1) % n } else { i }
}

pub fn select(i: usize) {
    CURRENT.store(i.min(all().len() - 1), Ordering::Relaxed);
}

pub fn get() -> &'static Theme {
    &all()[index()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nixos_tokens() {
        let c: ThemeConfig = toml::from_str("bg = \"24273a\"\naccent = \"#8aadf4\"").unwrap();
        let t = Theme::from_config(c).unwrap();
        assert_eq!(t.bg, Color::Rgb(0x24, 0x27, 0x3a));
        assert_eq!(t.accent, Color::Rgb(0x8a, 0xad, 0xf4));
        assert!(t.nicks.is_empty());
        assert_ne!(t.nick("ann"), t.nick("bob"));
        assert!(toml::from_str::<ThemeConfig>("bogus = \"000000\"").is_err());
        assert!(hex("12345").is_err());
    }

    #[test]
    fn gives_each_nick_its_own_color() {
        let names: Vec<String> = (0..30).map(|i| format!("nick{i}")).collect();
        for t in SPECS.iter().map(Spec::theme) {
            let m = t.assign(&names, &Default::default());
            let mut colors: Vec<Color> = m.values().copied().collect();
            colors.sort_by_key(|c| format!("{c:?}"));
            colors.dedup();
            assert_eq!(colors.len(), 30, "{}", t.name);
        }
        let c: ThemeConfig = toml::from_str("nick_look = \"pill\"").unwrap();
        assert_eq!(Theme::from_config(c).unwrap().nick_look, NickLook::Pill);
    }

    #[test]
    fn mixes_and_converts() {
        assert_eq!(
            mix(rgb(0xffffff), rgb(0x000000), 0.5),
            Color::Rgb(128, 128, 128)
        );
        let c = rgb(0xe75480);
        let (h, s, l) = hsl(c);
        assert_eq!(from_hsl(h, s, l), c);
        assert!(SPECS.iter().map(Spec::theme).any(|t| t.light));
        for t in SPECS.iter().map(Spec::theme) {
            for n in ["ann", "bob", "carol", "dave", "x"] {
                assert!(contrast(t.nick(n), t.bg) >= 4.5, "{} {n}", t.name);
            }
        }
    }
}
