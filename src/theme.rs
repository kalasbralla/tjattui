use std::sync::OnceLock;

use anyhow::{Context, Result, bail};
use ratatui::style::Color;
use serde::Deserialize;

// Token names follow local.theme.color in the nixos repo (docs/THEMING.md).
#[derive(Debug, Clone)]
pub struct Theme {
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
    pub nicks: Vec<Color>,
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
}

const fn rgb(v: u32) -> Color {
    Color::Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

// Grafana dark theme, see grafana/packages/grafana-data/src/themes/createColors.ts
impl Default for Theme {
    fn default() -> Self {
        Self {
            bg: rgb(0x181b1f),
            surface: rgb(0x111217),
            overlay: rgb(0x22252b),
            subtle: rgb(0x5c5f68),
            muted: rgb(0x8d8d9a),
            fg: rgb(0xccccdc),
            bright: rgb(0xffffff),
            error: rgb(0xf2495c),
            warning: rgb(0xff9830),
            success: rgb(0x73bf69),
            accent: rgb(0x6e9fff),
            accent2: rgb(0xb877d9),
            // Same nick palette as the mombot word cloud (mombot grafana/common.py).
            nicks: [
                0x73bf69, 0xf2cc0c, 0x8ab8ff, 0xff780a, 0xf2495c, 0x5794f2, 0xb877d9, 0xfade2a,
                0x56a64b, 0xff9830,
            ]
            .map(rgb)
            .to_vec(),
        }
    }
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
    pub fn from_config(c: Option<ThemeConfig>) -> Result<Self> {
        let mut t = Self::default();
        let Some(c) = c else { return Ok(t) };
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
        // Without a list, use the nick colors of mombot-watch in the nixos repo.
        t.nicks = match &c.nicks {
            Some(n) if !n.is_empty() => n.iter().map(|s| hex(s)).collect::<Result<_>>()?,
            _ => vec![t.accent, t.accent2, t.success, t.bright],
        };
        Ok(t)
    }

    pub fn nick(&self, nick: &str) -> Color {
        let h = nick
            .to_lowercase()
            .bytes()
            .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        self.nicks[h as usize % self.nicks.len()]
    }
}

static THEME: OnceLock<Theme> = OnceLock::new();

pub fn set(t: Theme) {
    let _ = THEME.set(t);
}

pub fn get() -> &'static Theme {
    THEME.get_or_init(Theme::default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nixos_tokens() {
        let c: ThemeConfig = toml::from_str("bg = \"24273a\"\naccent = \"#8aadf4\"").unwrap();
        let t = Theme::from_config(Some(c)).unwrap();
        assert_eq!(t.bg, Color::Rgb(0x24, 0x27, 0x3a));
        assert_eq!(t.accent, Color::Rgb(0x8a, 0xad, 0xf4));
        assert_eq!(t.nicks.len(), 4);
        assert!(toml::from_str::<ThemeConfig>("bogus = \"000000\"").is_err());
        assert!(hex("12345").is_err());
    }
}
