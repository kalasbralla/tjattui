use std::collections::{HashMap, HashSet};
use std::ops::Range;

use chrono::{Local, TimeZone};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Offset, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Padding, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState, Shadow, Sparkline,
};
use ratatui_image::{CropOptions, FilterType, FontSize, Resize, StatefulImage};
use tachyonfx::{Interpolation, Motion, fx};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{
    App, Conn, Drag, ICON_ROW, InfoHit, MENU, NAME_ROW, PANEL_ROW, PROFILE_TABS, TOGGLES, Target,
    hint_label, panel_size,
};
use crate::config::{Air, MsgStyle, PANELS, UiConfig};
use crate::model::{self, Buffer, Kind};
use crate::preview::{self, Cache, Card, Preview, VIDEO_COLS};

pub const KEYS: [(&str, &str); 39] = [
    ("C-k", "jump to a buffer, fuzzy"),
    ("C-f", "search, Tab: this buffer or all"),
    ("C-n / C-p", "next / previous buffer"),
    ("M-Up / M-Down", "previous / next buffer"),
    ("M-1 .. M-0", "buffer 1 to 10"),
    ("M-a", "next buffer with activity"),
    ("M-h", "hide the buffer"),
    ("click", "a buffer, link, image, video or nick"),
    ("drag", "select text in the chat, it is copied"),
    ("PgUp / PgDn", "scroll, also the wheel"),
    ("Up / Down", "your earlier messages"),
    ("Tab", "complete a nick"),
    ("C-o", "hints on the links, images and videos"),
    ("  a-z / A-Z", "open / open in the browser"),
    ("  Enter", "open the newest link"),
    ("image", "Left/Right more, o browser, Esc close"),
    ("video site", "opens in mpv, with sound"),
    ("video file", "plays muted in the chat"),
    ("  M-v", "full screen, Space pause, m mpv"),
    ("  M-p / Esc", "pause / stop"),
    ("M-u", "links of the nick at the cursor"),
    ("click nick", "the page of the nick"),
    ("  Tab / l / m", "page: tabs / links / mention"),
    ("Esc", "all links again"),
    ("M-g, ▦", "gallery of all images, Esc back"),
    ("wheel", "over a panel scrolls the panel"),
    ("F1", "settings, panels and keys"),
    ("F2", "sidebar"),
    ("F3", "channel list"),
    ("F4", "minimal mode"),
    ("F5", "dashboard: stat row"),
    ("F6", "themes, with a live preview"),
    ("F7", "daily stats, ←/→ for other days"),
    ("F8", "a random theme"),
    ("F10, click ≡", "open the menu"),
    ("C-c, /quit", "quit"),
    ("", ""),
    ("style", "F1: slack, rail or classic"),
    ("panels", "F1: images, links, nicks, stats"),
];
use crate::app::XAct;
use crate::daily;
use crate::theme::{self, NickLook, Theme};
use crate::transfer;
use crate::video;

const RAIL: &str = "▎";
// The avatar chip and a space.
const AVATAR_W: usize = 4;
// Smaller windows are minimal.
const COMPACT_W: u16 = 90;
const COMPACT_H: u16 = 16;

fn t() -> &'static Theme {
    theme::get()
}

// The color of the nick in this frame: its own color in the open buffer, else from the theme.
fn nick_color(nick: &str) -> Color {
    NICKS
        .with_borrow(|m| m.get(&nick.to_lowercase()).copied())
        .unwrap_or_else(|| t().nick(nick))
}

// A nick in the look of the theme. Returns the spans and their width.
fn nick_spans(nick: &str, color: Color) -> Vec<Span<'static>> {
    match t().nick_look {
        NickLook::Bold => vec![Span::styled(
            nick.to_string(),
            Style::new().fg(color).bold(),
        )],
        NickLook::Underline => vec![Span::styled(
            nick.to_string(),
            Style::new().fg(color).bold().underlined(),
        )],
        NickLook::Brackets => vec![
            Span::styled("‹", Style::new().fg(t().dim)),
            Span::styled(nick.to_string(), Style::new().fg(color).bold()),
            Span::styled("›", Style::new().fg(t().dim)),
        ],
        NickLook::Pill => {
            let (a, b) = caps();
            vec![Span::styled(
                format!("{a}{nick}{b}"),
                Style::new()
                    .fg(color)
                    .bg(theme::mix(color, t().bg, 0.16))
                    .bold(),
            )]
        }
    }
}

thread_local! {
    // The glow of mentions in this frame (App::pulse), for the classic and rail styles.
    static GLOW: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    // True while the sidebar is on screen, for the width of the nick column.
    static SIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    // The colors of the nicks of the open buffer, each one of its own (Theme::assign).
    static NICKS: std::cell::RefCell<HashMap<String, Color>> = std::cell::RefCell::new(HashMap::new());
    // The theme and the names that NICKS was made for. Theme::assign takes about 60 ms for a
    // channel of 650 nicks, so it runs only when they change.
    static NICKS_OF: std::cell::RefCell<(usize, Vec<String>)> = const { std::cell::RefCell::new((usize::MAX, Vec::new())) };
    // The images of this frame. A popup removes the ones under it, as a sixel would cover it.
    static DRAWN: std::cell::RefCell<Vec<Rect>> = const { std::cell::RefCell::new(Vec::new()) };
    // The area of the popup of this frame, for its sweep in.
    static POPUP: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
    // True while the sidebar draws its panels as sections of one box.
    static SECTION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// A panel has a rounded box. In the sidebar it is a section of one box: it has no bottom, and
// draw_sidebar turns the top corners of the later sections into joints and draws the bottom.
fn panel<'a>(title: impl Into<Line<'a>>) -> Block<'a> {
    let block = if SECTION.with(|s| s.get()) {
        Block::new()
            .borders(Borders::TOP | Borders::LEFT | Borders::RIGHT)
            .border_type(BorderType::Rounded)
    } else {
        Block::bordered().border_type(BorderType::Rounded)
    };
    block
        .border_style(Style::new().fg(t().line))
        .title(title)
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(t().bg).fg(t().fg))
}

fn title(s: &str) -> Span<'static> {
    Span::styled(format!(" {s} "), Style::new().fg(t().accent).bold())
}

// A title with an icon before it.
fn ititle(icon: &str, s: &str) -> Span<'static> {
    Span::styled(format!(" {icon} {s} "), Style::new().fg(t().accent).bold())
}

// A rounded chip: with Nerd Fonts its ends are half circles, which round_caps colors.
fn chip(s: impl Into<String>, fg: Color, bg: Color) -> Span<'static> {
    let (l, r) = caps();
    Span::styled(
        format!("{l}{}{r}", s.into()),
        Style::new().fg(fg).bg(bg).bold(),
    )
}

fn caps() -> (&'static str, &'static str) {
    if crate::icons::nerd() {
        (CAP_L, CAP_R)
    } else {
        (" ", " ")
    }
}

// Powerline extra glyphs of Nerd Fonts: left and right half circle.
const CAP_L: &str = "\u{e0b6}";
const CAP_R: &str = "\u{e0b4}";

// A tab: the active one has the color of the page under it.
fn tab(label: &str, active: bool) -> Span<'static> {
    let (l, r) = caps();
    let style = if active {
        Style::new().fg(t().accent).bg(t().bg).bold()
    } else {
        Style::new().fg(t().soft).bg(t().overlay)
    };
    Span::styled(format!("{l}{label}{r}"), style)
}

// The ends of each chip get the color of the chip in front and of the cell next to them behind.
fn round_caps(f: &mut Frame) {
    let buf = f.buffer_mut();
    let area = buf.area;
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            let sym = buf[(x, y)].symbol().to_string();
            let left = sym == CAP_L;
            if !left && sym != CAP_R {
                continue;
            }
            let own = buf[(x, y)].bg;
            let side = if left {
                x.checked_sub(1).filter(|&n| n >= area.left())
            } else {
                Some(x + 1).filter(|&n| n < area.right())
            };
            let behind = side
                .map(|n| &buf[(n, y)])
                .filter(|c| c.symbol() != CAP_L && c.symbol() != CAP_R)
                .map_or(t().bg, |c| if c.bg == Color::Reset { t().bg } else { c.bg });
            let c = &mut buf[(x, y)];
            c.set_fg(own);
            c.set_bg(behind);
        }
    }
}

// Each character gets a color between a and b.
fn gradient(s: &str, a: Color, b: Color) -> Vec<Span<'static>> {
    let n = s.chars().count().max(2) - 1;
    s.chars()
        .enumerate()
        .map(|(i, c)| {
            let k = 1.0 - i as f32 / n as f32;
            Span::styled(c.to_string(), Style::new().fg(theme::mix(a, b, k)).bold())
        })
        .collect()
}

// The colors of a rainbow of the theme, from its accents only, so the header never looks like a
// nick.
fn rainbow_stops() -> Vec<Color> {
    vec![t().accent, t().accent2, t().success, t().accent]
}

// Each character a step of the rainbow, one pass over the text.
fn rainbow(s: &str) -> Vec<Span<'static>> {
    let stops = rainbow_stops();
    let n = s.chars().count().max(2) - 1;
    s.chars()
        .enumerate()
        .map(|(i, c)| {
            let p = i as f32 / n as f32 * (stops.len() - 1) as f32;
            let k = p.floor() as usize;
            let next = stops[(k + 1).min(stops.len() - 1)];
            let col = theme::mix(next, stops[k], p - k as f32);
            Span::styled(c.to_string(), Style::new().fg(col))
        })
        .collect()
}

pub fn draw(f: &mut Frame, app: &mut App) {
    crate::icons::set_nerd(app.ui.nerd_icons);
    let names: Vec<String> = app.buffer().map_or_else(Vec::new, |b| {
        let mut v: Vec<String> = b.nicks.iter().map(|n| n.name.clone()).collect();
        let mut seen: HashSet<&str> = HashSet::new();
        for l in &b.lines {
            if let Some(n) = l.nick.as_deref()
                && seen.insert(n)
            {
                v.push(n.to_string());
            }
        }
        v
    });
    let key = (theme::index(), names);
    if NICKS_OF.with_borrow(|k| *k != key) {
        NICKS.set(t().assign(&key.1));
        NICKS_OF.set(key);
    }
    DRAWN.with_borrow_mut(Vec::clear);
    app.hits.clear();
    app.spots.clear();
    app.nick_hits.clear();
    app.edges.clear();
    app.scroll_rects.clear();
    app.panel_rects.clear();
    app.closers.clear();
    app.menu_rect = None;

    draw_main(f, app);
    let mut urls: Vec<(u16, Target)> = app
        .hits
        .iter()
        .filter(|(_, t)| *t != Target::Menu)
        .map(|(r, t)| (r.y, t.clone()))
        .collect();
    urls.sort_by_key(|(y, _)| std::cmp::Reverse(*y));
    app.hint_targets.clear();
    if app.hits.iter().any(|(_, t)| *t == Target::Menu) {
        app.hint_targets.push(Target::Menu);
    }
    for (_, t) in urls {
        if !app.hint_targets.contains(&t) {
            app.hint_targets.push(t);
        }
    }
    draw_selection(f, app);
    draw_hints(f, app);
    draw_menu(f, app);
    draw_link_info(f, app);
    draw_topic(f, app);
    draw_picker(f, app);
    draw_switcher(f, app);
    draw_search(f, app);
    draw_viewer(f, app);
    hover(f, app);
    round_caps(f);
    effects(f, app);
}

fn menu_button(f: &mut Frame, app: &mut App, x: u16, y: u16) {
    f.buffer_mut()
        .set_string(x, y, "≡", Style::new().fg(t().accent).bold());
    let r = Rect {
        x,
        y,
        width: 1,
        height: 1,
    };
    app.hits.push((r, Target::Menu));
    app.spots.push((x, y, Target::Menu));
}

fn draw_hints(f: &mut Frame, app: &App) {
    let Some(typed) = &app.hint else { return };
    let n = app.hint_targets.len();
    let right = f.area().right();
    let style = Style::new().fg(t().bg).bg(t().warning).bold();
    for (x, y, target) in &app.spots {
        let Some(i) = app.hint_targets.iter().position(|t| t == target) else {
            continue;
        };
        let label = hint_label(i, n);
        if label.starts_with(typed.as_str()) && *x < right {
            f.buffer_mut()
                .set_stringn(*x, *y, &label, (right - x) as usize, style);
        }
    }
}

fn draw_menu(f: &mut Frame, app: &mut App) {
    if !app.menu {
        return;
    }
    let Some(&(button, _)) = app.hits.iter().find(|(_, t)| *t == Target::Menu) else {
        app.menu = false;
        return;
    };
    let area = f.area();
    let h = MENU.len() as u16 + 2;
    let w = 30.min(area.width);
    let y = if button.y + 1 + h <= area.bottom() {
        button.y + 1
    } else {
        button.y.saturating_sub(h)
    };
    let x = button.x.min(area.right().saturating_sub(w));
    let rect = Rect {
        x,
        y,
        width: w,
        height: h.min(area.height),
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(title("menu"))
        .border_style(Style::new().fg(t().accent2))
        .style(Style::new().bg(t().surface).fg(t().fg));
    let inner = block.inner(rect);
    let n = MENU.len();
    let rows: Vec<Line> = MENU
        .iter()
        .enumerate()
        .map(|(i, (label, key))| {
            let pad = (inner.width as usize).saturating_sub(5 + label.width() + key.width());
            Line::from(vec![
                chip(hint_label(i, n), t().bg, t().accent2),
                Span::raw(" "),
                Span::styled(*label, Style::new().fg(t().fg)),
                Span::raw(" ".repeat(pad)),
                Span::styled(*key, Style::new().fg(t().dim)),
            ])
        })
        .collect();
    lift(f, rect, true);
    f.render_widget(Paragraph::new(rows).block(block), rect);
    app.menu_rect = Some(inner);
}

// A popup floats: the screen behind it goes dark when dim is set, and a soft shadow falls to
// its lower right. Then the popup area is cleared.
fn lift(f: &mut Frame, rect: Rect, dim: bool) {
    let buf = f.buffer_mut();
    if dim {
        let dark = theme::mix(Color::Rgb(0, 0, 0), t().bg, 0.35);
        let area = buf.area;
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                let c = &mut buf[(x, y)];
                let bg = if c.bg == Color::Reset { t().bg } else { c.bg };
                c.bg = theme::mix(dark, bg, 0.55);
                if let Color::Rgb(..) = c.fg {
                    c.fg = theme::mix(c.fg, c.bg, 0.55);
                }
            }
        }
    }
    POPUP.set(Some(rect));
    let cover = Rect {
        width: rect.width + 2,
        height: rect.height + 1,
        ..rect
    };
    let under: Vec<Rect> =
        DRAWN.with_borrow_mut(|d| d.extract_if(.., |r| r.intersects(cover)).collect());
    let dark = theme::mix(Color::Rgb(0, 0, 0), t().bg, 0.35);
    for r in under {
        for y in r.top()..r.bottom().min(f.area().bottom()) {
            for x in r.left()..r.right().min(f.area().right()) {
                let c = &mut f.buffer_mut()[(x, y)];
                c.reset();
                c.bg = theme::mix(dark, t().bg, 0.55);
            }
        }
    }
    let shadow = Shadow::custom(ratatui::widgets::dimmed()).offset(Offset::new(2, 1));
    f.render_widget(&shadow, rect);
    f.render_widget(Clear, rect);
}

// A nick under the mouse glows as a button: a pill in its color with soft half block ends, and
// it lights up when the mouse comes. Each target gets the hand pointer.
fn hover(f: &mut Frame, app: &mut App) {
    let Some(pos) = app.hover else {
        return;
    };
    let popup = app.menu || app.topic_view || app.link_info.is_some() || app.switcher.is_some();
    let nick = if popup {
        None
    } else {
        app.nick_hits
            .iter()
            .find(|(r, _)| r.contains(pos))
            .cloned()
            .or_else(|| {
                app.hits.iter().find_map(|(r, t)| match t {
                    Target::Nick(n) if r.contains(pos) => Some((*r, n.clone())),
                    _ => None,
                })
            })
    };
    let target = nick.is_some()
        || app.hits.iter().any(|(r, _)| r.contains(pos))
        || app.closers.iter().any(|(r, _)| r.contains(pos))
        || app.info_hits.iter().any(|(r, _)| r.contains(pos))
        || app.tab_hits.iter().any(|(r, _)| r.contains(pos));
    if target != app.pointer {
        app.pointer = target;
        crate::app::set_pointer(target);
    }
    let Some((r, name)) = nick else {
        app.hover_nick = None;
        app.fx.cancel_unique_effect("hover");
        return;
    };
    // Only the cells of the name: a nick cell can have padding.
    let buf = f.buffer_mut();
    let row = r.y;
    let cells: Vec<u16> = (r.x..r.right())
        .filter(|&x| x < buf.area.right() && buf[(x, row)].symbol() != " ")
        .collect();
    let (Some(&a), Some(&b)) = (cells.first(), cells.last()) else {
        return;
    };
    let color = nick_color(&name);
    let glow = theme::mix(color, t().bg, 0.32);
    for x in a..=b {
        let c = &mut buf[(x, row)];
        c.set_bg(glow);
        c.set_fg(t().bright);
        c.modifier.insert(Modifier::BOLD);
    }
    let area = buf.area;
    for (x, edge) in [(a.checked_sub(1), caps().0), (Some(b + 1), caps().1)] {
        if let Some(x) = x
            && x < area.right()
            && buf[(x, row)].symbol() == " "
        {
            let c = &mut buf[(x, row)];
            c.set_symbol(edge);
            c.set_bg(glow);
        }
    }
    let lit = Rect {
        x: a.saturating_sub(1),
        y: row,
        width: (b + 2).min(area.right()) - a.saturating_sub(1),
        height: 1,
    };
    hover_card(f, app, &name, row, a);
    if app.hover_nick.as_deref() != Some(name.as_str()) && app.ui.effects {
        app.fx.add_unique_effect(
            "hover",
            fx::fade_from(color, t().bg, (260, Interpolation::QuadOut)).with_area(lit),
        );
    }
    app.hover_nick = Some(name);
}

// A small card next to a hovered nick: its mode, place, numbers and last message.
fn hover_card(f: &mut Frame, app: &mut App, nick: &str, row: u16, x: u16) {
    let Some(b) = app.buffer() else { return };
    let all: Vec<&Buffer> = app.state.buffers.iter().collect();
    let fx = crate::profile::facts(b, &all, nick);
    let color = nick_color(nick);
    let now = Local::now().timestamp();
    let mode = b
        .nicks
        .iter()
        .find(|n| n.name.eq_ignore_ascii_case(nick))
        .map_or("not here", |n| match n.prefix.chars().next() {
            Some('~' | '&' | '@') => "operator",
            Some('%') => "half-op",
            Some('+') => "voiced",
            _ => "member",
        });
    let last = b
        .lines
        .iter()
        .rev()
        .find(|l| {
            matches!(l.kind, Kind::Msg | Kind::Action)
                && l.nick
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(nick))
        })
        .map(|l| l.message.clone());
    let w = 44u16;
    let iw = (w - 4) as usize;
    let mut name = vec![Span::styled(
        format!("{} ", crate::icons::nick(&t().name)),
        Style::new().fg(color),
    )];
    name.extend(gradient(nick, color, t().accent2));
    name.push(Span::styled(format!("  {mode}"), Style::new().fg(t().dim)));
    let mut rows = vec![
        Line::from(name),
        Line::from(vec![
            Span::styled(fx.msgs.to_string(), Style::new().fg(t().accent).bold()),
            Span::styled(" msgs  ", Style::new().fg(t().dim)),
            Span::styled(
                format!("{}%", fx.share),
                Style::new().fg(t().accent2).bold(),
            ),
            Span::styled(" of talk  ", Style::new().fg(t().dim)),
            Span::styled(
                if fx.rank > 0 {
                    format!("#{}", fx.rank)
                } else {
                    "-".into()
                },
                Style::new().fg(t().warning).bold(),
            ),
            Span::styled(
                format!("  seen {}", fx.last.map_or("-".into(), |l| age(now - l))),
                Style::new().fg(t().dim),
            ),
        ]),
    ];
    if let Some(m) = last {
        rows.push(Line::from(Span::styled(
            fit_left(&format!("“{m}”"), iw),
            Style::new().fg(t().soft).italic(),
        )));
    }
    rows.push(Line::from(Span::styled(
        "click for the profile",
        Style::new().fg(t().line),
    )));
    let h = rows.len() as u16 + 2;
    let area = f.area();
    let y = if row + 1 + h <= area.bottom() {
        row + 1
    } else {
        row.saturating_sub(h)
    };
    let rect = Rect {
        x: x.min(area.right().saturating_sub(w + 2)),
        y,
        width: w.min(area.width),
        height: h,
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(color))
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(t().surface).fg(t().fg));
    lift(f, rect, false);
    f.render_widget(Paragraph::new(rows).block(block), rect);
}

// The animations of tachyonfx run over the drawn buffer, at the end of each frame.
fn effects(f: &mut Frame, app: &mut App) {
    let now = std::time::Instant::now();
    let dt = (now - app.fx_last).min(std::time::Duration::from_millis(50));
    app.fx_last = now;
    let popup = POPUP.take();
    if !app.ui.effects {
        app.fx_theme = None;
        return;
    }
    let area = f.area();
    if !app.fx_started {
        app.fx_started = true;
        let header = Rect { height: 1, ..area };
        app.fx
            .add_effect(fx::coalesce((900, Interpolation::QuadOut)).with_area(header));
    }
    if let Some((fg, bg)) = app.fx_theme.take() {
        app.fx.add_unique_effect(
            "theme",
            fx::fade_from(fg, bg, (450, Interpolation::QuadOut)).with_area(area),
        );
    }
    if let Some(r) = popup
        && !app.fx_popup
    {
        app.fx.add_unique_effect(
            "popup",
            fx::sweep_in(
                Motion::UpToDown,
                6,
                0,
                t().surface,
                (220, Interpolation::QuadOut),
            )
            .with_area(r),
        );
    }
    app.fx_popup = popup.is_some();
    app.fx.process_effects(dt, f.buffer_mut(), area);
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

// The page of a nick, as the profile of tjatt: the stats at the top, then its messages, links and
// images side by side. A narrow window shows one of them, with tabs.
fn draw_profile(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(p) = app.profile.as_ref() else {
        return;
    };
    let (nick, tab, scroll) = (p.nick.clone(), p.tab, p.scroll);
    let Some(b) = app.buffer() else { return };
    let all: Vec<&Buffer> = app.state.buffers.iter().collect();
    let fx = crate::profile::facts(b, &all, &nick);
    let images = image_items(app, Some(&nick)).len();
    let color = nick_color(&nick);
    let now = Local::now().timestamp();
    let mode = b
        .nicks
        .iter()
        .find(|n| n.name.eq_ignore_ascii_case(&nick))
        .map(|n| match n.prefix.chars().next() {
            Some('~' | '&' | '@') => ("operator", t().success),
            Some('%') => ("half-op", t().accent),
            Some('+') => ("voiced", t().warning),
            _ => ("in the channel", t().soft),
        })
        .unwrap_or(("not in the channel", t().dim));
    let since = |t: Option<i64>| t.map_or_else(|| "-".to_string(), |t| age(now - t));
    let mine: Vec<(i64, String)> = b
        .lines
        .iter()
        .rev()
        .filter(|l| matches!(l.kind, Kind::Msg | Kind::Action))
        .filter(|l| {
            l.nick
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(&nick))
        })
        .map(|l| (l.time, l.message.clone()))
        .collect();
    let chan = b.name().to_string();
    // The lines of the nick as a buffer of their own, drawn as the chat draws a log.
    let log = Buffer {
        lines: b
            .lines
            .iter()
            .filter(|l| matches!(l.kind, Kind::Msg | Kind::Action))
            .filter(|l| {
                l.nick
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&nick))
            })
            .cloned()
            .collect(),
        nicks: b.nicks.clone(),
        ..Default::default()
    };
    let log_ui = UiConfig {
        hide_image_urls: false,
        ..app.ui.clone()
    };
    let wide = area.width >= 120;
    let band_h = if wide && area.height >= 34 { 8 } else { 0 };
    let [head, band, tabs, body] = Layout::vertical([
        Constraint::Length(12),
        Constraint::Length(band_h),
        Constraint::Length(u16::from(!wide)),
        Constraint::Fill(1),
    ])
    .areas(area);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(color))
        .title(Line::from(vec![
            Span::styled(format!(" {} ", t().glyph), Style::new().fg(color)),
            Span::styled("profile ", Style::new().fg(t().dim)),
        ]))
        .title_bottom(Line::from(vec![
            Span::raw(" "),
            chip("m", t().accent, t().overlay),
            Span::styled(" mention  ", Style::new().fg(t().dim)),
            chip("l", t().accent, t().overlay),
            Span::styled(" links in the sidebar  ", Style::new().fg(t().dim)),
            chip("Tab", t().accent, t().overlay),
            Span::styled(" tabs  ", Style::new().fg(t().dim)),
            chip("Esc", t().accent, t().overlay),
            Span::styled(" back ", Style::new().fg(t().dim)),
        ]))
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(theme::mix(color, t().bg, 0.04)).fg(t().fg));
    let inner = block.inner(head);
    f.render_widget(block, head);
    let [who, stats, when] = Layout::horizontal([
        Constraint::Length(44),
        Constraint::Fill(1),
        Constraint::Length(if wide { 54 } else { 0 }),
    ])
    .spacing(2)
    .areas(inner);
    // The avatar, the name and the place.
    let av_cols = 14u16.min(who.width);
    let av = app.avatar(&nick, av_cols);
    let av_rows = (av.rows as u16).min(who.height);
    f.render_stateful_widget(
        StatefulImage::default(),
        Rect {
            x: who.x,
            y: who.y,
            width: av_cols,
            height: av_rows,
        },
        &mut av.proto,
    );
    DRAWN.with_borrow_mut(|d| {
        d.push(Rect {
            x: who.x,
            y: who.y,
            width: av_cols,
            height: av_rows,
        })
    });
    let text_x = who.x + av_cols + 2;
    let side = Rect {
        x: text_x,
        width: who.right().saturating_sub(text_x),
        ..who
    };
    let mut name = gradient(&nick, color, t().accent2);
    name.insert(0, Span::raw(""));
    let rows = vec![
        Line::from(name),
        Line::from(vec![
            Span::styled("● ", Style::new().fg(mode.1)),
            Span::styled(mode.0, Style::new().fg(mode.1).bold()),
        ]),
        Line::from(Span::styled(format!("in {chan}"), Style::new().fg(t().dim))),
        Line::default(),
        Line::from(if fx.rank > 0 {
            vec![
                Span::styled(format!("#{}", fx.rank), Style::new().fg(t().warning).bold()),
                Span::styled(
                    format!(" of {} talkers", fx.talkers),
                    Style::new().fg(t().dim),
                ),
            ]
        } else {
            vec![Span::styled(
                "quiet in the backlog",
                Style::new().fg(t().dim),
            )]
        }),
        Line::from(vec![
            Span::styled("seen ", Style::new().fg(t().dim)),
            Span::styled(format!("{} ago", since(fx.last)), Style::new().fg(t().soft)),
        ]),
    ];
    f.render_widget(Paragraph::new(rows), side);
    let hues = rainbow_stops();
    // The numbers as tiles, two rows of four.
    let tiles = [
        (fx.msgs.to_string(), "messages", t().accent),
        (format!("{}%", fx.share), "of the talk", t().accent2),
        (fx.avg_words().to_string(), "words/msg", t().success),
        (fx.links.to_string(), "links", t().warning),
        (images.to_string(), "images", t().warning),
        (fx.questions.to_string(), "questions", t().accent),
        (fx.days.to_string(), "active days", t().accent2),
        (format!("{}d", fx.streak), "streak", t().success),
    ];
    let tw = (stats.width / 4).max(8);
    for (i, (v, label, c)) in tiles.into_iter().enumerate() {
        let r = Rect {
            x: stats.x + (i as u16 % 4) * tw,
            y: stats.y + 1 + (i as u16 / 4) * 4,
            width: tw.saturating_sub(1),
            height: 3,
        };
        if r.bottom() > stats.bottom() || r.right() > stats.right() + 1 {
            continue;
        }
        f.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(v, Style::new().fg(c).bold())),
                Line::from(Span::styled(label, Style::new().fg(t().dim))),
            ])
            .block(
                Block::new()
                    .borders(Borders::LEFT)
                    .border_type(BorderType::Thick)
                    .border_style(Style::new().fg(theme::mix(c, t().bg, 0.6)))
                    .padding(Padding::left(1)),
            ),
            r,
        );
    }
    // When the nick talks: a week by hour heatmap.
    if when.width > 0 {
        let max = fx.week.iter().flatten().copied().max().unwrap_or(0).max(1);
        let mut rows = vec![Line::from(vec![
            Span::styled("when ", Style::new().fg(t().accent2).bold()),
            Span::styled(
                format!("· first {} ago", since(fx.first)),
                Style::new().fg(t().dim),
            ),
        ])];
        for (d, name) in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            .iter()
            .enumerate()
        {
            let mut v = vec![Span::styled(format!("{name} "), Style::new().fg(t().dim))];
            for &n in &fx.week[d] {
                let c = if n == 0 {
                    theme::mix(t().line, t().bg, 0.5)
                } else {
                    theme::mix(color, t().bg, 0.3 + 0.7 * n as f32 / max as f32)
                };
                v.push(Span::styled("■ ", Style::new().fg(c)));
            }
            rows.push(Line::from(v));
        }
        let mut axis = String::from("   ");
        for h in (0..24).step_by(6) {
            axis.push_str(&format!("{h:<12}"));
        }
        rows.push(Line::from(Span::styled(axis, Style::new().fg(t().dim))));
        f.render_widget(Paragraph::new(rows), when);
    }
    closer(f, app, head, "profile");
    // Who the nick talks with, its words and its buffers.
    if band.height > 0 {
        let [with, words, bufs] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Fill(1),
            Constraint::Fill(1),
        ])
        .spacing(1)
        .areas(band);
        let bar = |n: usize, max: usize, w: usize, c: Color| {
            let k = (n * w).div_ceil(max.max(1)).min(w);
            vec![
                Span::styled("━".repeat(k), Style::new().fg(c)),
                Span::styled(
                    "━".repeat(w - k),
                    Style::new().fg(theme::mix(t().line, t().bg, 0.5)),
                ),
            ]
        };
        let block = panel(title("talks with"));
        let inner = block.inner(with);
        f.render_widget(block, with);
        let mut rows = Vec::new();
        let max = fx
            .talks_to
            .iter()
            .chain(&fx.named_by)
            .map(|(_, n)| *n)
            .max()
            .unwrap_or(1);
        let bw = (inner.width as usize).saturating_sub(22).max(4);
        for (arrow, list) in [("→", &fx.talks_to), ("←", &fx.named_by)] {
            for (n, c) in list.iter().take(3) {
                if (rows.len() as u16) < inner.height {
                    app.hits.push((
                        Rect {
                            y: inner.y + rows.len() as u16,
                            height: 1,
                            ..inner
                        },
                        Target::Nick(n.clone()),
                    ));
                }
                let nc = nick_color(n);
                let mut v = vec![
                    Span::styled(format!("{arrow} "), Style::new().fg(t().dim)),
                    Span::styled(format!("{:<12} ", fit_left(n, 12)), Style::new().fg(nc)),
                ];
                v.extend(bar(*c, max, bw, nc));
                v.push(Span::styled(format!(" {c}"), Style::new().fg(t().dim)));
                rows.push(Line::from(v));
            }
        }
        if rows.is_empty() {
            rows.push(Line::from(Span::styled(
                "names nobody, nobody names it",
                Style::new().fg(t().dim).italic(),
            )));
        }
        f.render_widget(Paragraph::new(rows), inner);
        let block = panel(title("top words"));
        let inner = block.inner(words);
        f.render_widget(block, words);
        let wmax = fx.words_top.first().map_or(1, |w| w.1);
        let mut spans = Vec::new();
        for (i, (w, n)) in fx.words_top.iter().enumerate() {
            let c = hues[i % hues.len()];
            let mut st =
                Style::new().fg(theme::mix(c, t().bg, 0.5 + 0.5 * *n as f32 / wmax as f32));
            if *n * 2 >= wmax {
                st = st.bold();
            }
            spans.push(Span::styled(w.clone(), st));
            spans.push(Span::styled(format!("{n}  "), Style::new().fg(t().line)));
        }
        let mut para = vec![Line::from(spans)];
        if let Some(l) = &fx.longest {
            para.push(Line::default());
            para.push(Line::from(vec![
                Span::styled("longest ", Style::new().fg(t().dim)),
                Span::styled(format!("“{l}”"), Style::new().fg(t().soft).italic()),
            ]));
        }
        f.render_widget(
            Paragraph::new(para).wrap(ratatui::widgets::Wrap { trim: true }),
            inner,
        );
        let block = panel(title("buffers"));
        let inner = block.inner(bufs);
        f.render_widget(block, bufs);
        let bmax = fx.buffers.first().map_or(1, |b| b.1);
        let bw = (inner.width as usize).saturating_sub(24).max(4);
        let rows: Vec<Line> = fx
            .buffers
            .iter()
            .enumerate()
            .map(|(i, (name, n))| {
                if (i as u16) < inner.height {
                    app.hits.push((
                        Rect {
                            y: inner.y + i as u16,
                            height: 1,
                            ..inner
                        },
                        Target::Buffer(name.clone()),
                    ));
                }
                let c = hues[(i * 2) % hues.len()];
                let mut v = vec![Span::styled(
                    format!("{:<16} ", fit_left(name, 16)),
                    Style::new().fg(t().soft),
                )];
                v.extend(bar(*n, bmax, bw, c));
                v.push(Span::styled(format!(" {n}"), Style::new().fg(t().dim)));
                Line::from(v)
            })
            .collect();
        f.render_widget(Paragraph::new(rows), inner);
    }
    let draw_messages = |f: &mut Frame, a: Rect| {
        let block = panel(Line::from(vec![
            title("messages"),
            Span::styled(format!("{} ", mine.len()), Style::new().fg(t().dim)),
        ]));
        let inner = block.inner(a);
        f.render_widget(block, a);
        let chat = chat_rows(
            &log,
            inner.width as usize,
            inner.height as usize,
            scroll,
            &log_ui,
            &Cache::default(),
            ChatOpts::default(),
        );
        f.render_widget(Paragraph::new(chat.rows), inner);
    };
    app.tab_hits.clear();
    if tabs.height > 0 {
        let mut x = tabs.x + 1;
        for (i, name) in PROFILE_TABS.iter().enumerate() {
            let w = name.width() as u16 + 2;
            let r = Rect {
                x,
                width: w,
                ..tabs
            };
            f.render_widget(Line::from(self::tab(name, i == tab)), r);
            app.tab_hits.push((r, i));
            x += w + 1;
        }
        match tab {
            0 => draw_messages(f, body),
            1 => draw_link_cards(f, app, body, Some(&nick), false, "profile-links"),
            _ => draw_images(f, app, body, Some(&nick), "profile-images"),
        }
    } else {
        let [m, l, i] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Fill(1),
            Constraint::Fill(1),
        ])
        .spacing(1)
        .areas(body);
        draw_messages(f, m);
        draw_link_cards(f, app, l, Some(&nick), false, "profile-links");
        draw_images(f, app, i, Some(&nick), "profile-images");
    }
}

fn axis(cols_per_hour: usize) -> String {
    let mut out = String::new();
    for h in [0usize, 6, 12, 18, 23] {
        let col = h * cols_per_hour;
        out.push_str(&" ".repeat(col.saturating_sub(out.width())));
        out.push_str(&h.to_string());
    }
    out
}

// The shade of a count in a heatmap cell.
fn shade(n: u64, max: u64) -> &'static str {
    match (n * 4).div_ceil(max.max(1)) {
        0 => "·",
        1 => "░",
        2 => "▒",
        3 => "▓",
        _ => "█",
    }
}

// The stats of one day: the numbers, the hours, a leaderboard, who talks when, awards, words and
// mentions. Left and Right go to the other days.
fn draw_daily(f: &mut Frame, app: &mut App, area: Rect) {
    let back = app.daily.unwrap_or(0);
    let Some(b) = app.buffer() else { return };
    let all = daily::days(b);
    let Some(date) = all.iter().rev().nth(back).copied() else {
        let p = Paragraph::new(Span::styled(
            "no messages yet",
            Style::new().fg(t().dim).italic(),
        ))
        .block(panel(title("daily")));
        f.render_widget(p, area);
        closer(f, app, area, "daily");
        return;
    };
    let d = daily::day(b, date);
    let chan = b.name().to_string();
    let [head, top, bottom] = Layout::vertical([
        Constraint::Length(7),
        Constraint::Fill(1),
        Constraint::Length(10),
    ])
    .spacing(1)
    .areas(area);
    // The head: the date, the numbers and the hours.
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t().accent2))
        .title(Line::from(vec![
            Span::raw(" "),
            chip(t().glyph, t().bg, t().accent2),
            Span::styled(
                format!(" {chan} · {} ", date.format("%A %-d %B %Y")),
                Style::new().fg(t().bright).bold(),
            ),
            Span::styled(
                format!("day {} of {} ", all.len() - back, all.len()),
                Style::new().fg(t().dim),
            ),
        ]))
        .title_bottom(Line::from(vec![
            Span::raw(" "),
            chip("←/→", t().accent, t().overlay),
            Span::styled(" other days  ", Style::new().fg(t().dim)),
            chip("Esc", t().accent, t().overlay),
            Span::styled(" back ", Style::new().fg(t().dim)),
        ]))
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(t().bg).fg(t().fg));
    let inner = block.inner(head);
    f.render_widget(block, head);
    closer(f, app, head, "daily");
    let big = |v: String, label: &str, c: Color| {
        vec![
            Span::styled(v, Style::new().fg(c).bold()),
            Span::styled(format!(" {label}   "), Style::new().fg(t().dim)),
        ]
    };
    let mut numbers = [
        big(d.msgs.to_string(), "messages", t().accent),
        big(d.board.len().to_string(), "people", t().accent2),
        big(d.words.to_string(), "words", t().success),
        big(d.links.to_string(), "links", t().warning),
        big(format!("{}/{}", d.joins, d.parts), "joins/parts", t().soft),
    ]
    .concat();
    if let Some((h, n)) = d.busiest() {
        numbers.extend(big(
            format!("{h:02}:00"),
            &format!("busiest ({n})"),
            t().error,
        ));
    }
    let [nums, spark, ax] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .areas(inner);
    f.render_widget(Line::from(numbers), nums);
    let per = (inner.width as usize / 24).clamp(1, 6);
    f.render_widget(
        Sparkline::default()
            .data(
                d.hours
                    .iter()
                    .flat_map(|&h| std::iter::repeat_n(h, per))
                    .collect::<Vec<_>>(),
            )
            .style(Style::new().fg(t().accent)),
        Rect {
            width: ((24 * per) as u16).min(spark.width),
            ..spark
        },
    );
    f.render_widget(
        Line::from(Span::styled(axis(per), Style::new().fg(t().dim))),
        ax,
    );
    // The leaderboard and who talks when.
    let [board, when] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)])
        .spacing(1)
        .areas(top);
    let block = panel(title("leaderboard"));
    let inner = block.inner(board);
    f.render_widget(block, board);
    let max = d.board.first().map_or(1, |t| t.msgs.max(1));
    let bar_w = (inner.width as usize).saturating_sub(36).max(4);
    let mut rows = Vec::new();
    for (i, tk) in d.board.iter().enumerate().take(inner.height as usize) {
        app.hits.push((
            Rect {
                y: inner.y + i as u16,
                height: 1,
                ..inner
            },
            Target::Nick(tk.nick.clone()),
        ));
        let medal = match i {
            0 => Span::styled("◆ ", Style::new().fg(t().warning).bold()),
            1 => Span::styled("◆ ", Style::new().fg(t().soft).bold()),
            2 => Span::styled("◆ ", Style::new().fg(t().accent2).bold()),
            _ => Span::raw("  "),
        };
        let c = nick_color(&tk.nick);
        let n = (tk.msgs * bar_w).div_ceil(max);
        rows.push(Line::from(vec![
            Span::styled(format!("{:>2} ", i + 1), Style::new().fg(t().dim)),
            medal,
            Span::styled(
                format!("{:<14}", fit_left(&tk.nick, 14)),
                Style::new().fg(c).bold(),
            ),
            Span::styled("█".repeat(n), Style::new().fg(c)),
            Span::styled("░".repeat(bar_w - n), Style::new().fg(t().line)),
            Span::styled(
                format!(" {:>4}", tk.msgs),
                Style::new().fg(t().bright).bold(),
            ),
            Span::styled(
                format!(" {:>3}%", tk.msgs * 100 / d.msgs.max(1)),
                Style::new().fg(t().dim),
            ),
            Span::styled(format!(" {:>5}w", tk.words), Style::new().fg(t().dim)),
        ]));
    }
    f.render_widget(Paragraph::new(rows), inner);
    let block = panel(title("who talks when"));
    let inner = block.inner(when);
    f.render_widget(block, when);
    let per = ((inner.width as usize).saturating_sub(15) / 24).clamp(1, 3);
    let hmax = d
        .board
        .iter()
        .flat_map(|t| t.hours.iter().copied())
        .max()
        .unwrap_or(1);
    let mut rows = vec![Line::from(Span::styled(
        format!("{:15}{}", "", axis(per)),
        Style::new().fg(t().dim),
    ))];
    for (i, tk) in d
        .board
        .iter()
        .take(inner.height.saturating_sub(1) as usize)
        .enumerate()
    {
        app.hits.push((
            Rect {
                y: inner.y + 1 + i as u16,
                height: 1,
                ..inner
            },
            Target::Nick(tk.nick.clone()),
        ));
        let c = nick_color(&tk.nick);
        let mut spans = vec![Span::styled(
            format!("{:<14} ", fit_left(&tk.nick, 14)),
            Style::new().fg(c),
        )];
        for &n in &tk.hours {
            let g = shade(n, hmax);
            let col = if n == 0 { t().line } else { c };
            spans.push(Span::styled(g.repeat(per), Style::new().fg(col)));
        }
        rows.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(rows), inner);
    // Awards, words and mentions.
    let [awards, words, ment] = Layout::horizontal([
        Constraint::Fill(2),
        Constraint::Fill(1),
        Constraint::Fill(1),
    ])
    .spacing(1)
    .areas(bottom);
    let block = panel(title("awards"));
    let inner = block.inner(awards);
    f.render_widget(block, awards);
    let award = |icon: &str, name: &str, who: Option<&daily::Talker>, what: String| {
        Line::from(vec![
            Span::styled(format!("{icon} "), Style::new().fg(t().warning).bold()),
            Span::styled(format!("{name:<14}"), Style::new().fg(t().soft)),
            match who {
                Some(tk) => Span::styled(
                    format!("{:<14}", fit_left(&tk.nick, 14)),
                    Style::new().fg(nick_color(&tk.nick)).bold(),
                ),
                None => Span::styled("-", Style::new().fg(t().dim)),
            },
            Span::styled(what, Style::new().fg(t().dim)),
        ])
    };
    let mut rows = vec![
        award(
            "✎",
            "chatterbox",
            d.board.first(),
            d.board
                .first()
                .map_or(String::new(), |t| format!("{} messages", t.msgs)),
        ),
        award(
            "☀",
            "early bird",
            d.early(),
            d.early().map_or(String::new(), |t| clock(t.first)),
        ),
        award(
            "☾",
            "night owl",
            d.late(),
            d.late().map_or(String::new(), |t| clock(t.last)),
        ),
        award(
            "↗",
            "link dropper",
            d.most(|t| t.links),
            d.most(|t| t.links)
                .map_or(String::new(), |t| format!("{} links", t.links)),
        ),
        award(
            "?",
            "curious",
            d.most(|t| t.questions),
            d.most(|t| t.questions)
                .map_or(String::new(), |t| format!("{} questions", t.questions)),
        ),
    ];
    if let Some((nick, text)) = &d.longest {
        let tk = d.board.iter().find(|t| &t.nick == nick);
        rows.push(award(
            "¶",
            "novelist",
            tk,
            format!("{} chars", text.chars().count()),
        ));
        rows.push(Line::from(Span::styled(
            fit_left(&format!("  “{text}”"), inner.width as usize),
            Style::new().fg(t().soft).italic(),
        )));
    }
    f.render_widget(Paragraph::new(rows), inner);
    let list = |f: &mut Frame, a: Rect, name: &str, items: &[(String, usize)], nicks: bool| {
        let block = panel(title(name));
        let inner = block.inner(a);
        f.render_widget(block, a);
        let rows: Vec<Line> = items
            .iter()
            .take(inner.height as usize)
            .map(|(w, n)| {
                let c = if nicks { nick_color(w) } else { t().fg };
                Line::from(vec![
                    Span::styled(format!("{n:>3} "), Style::new().fg(t().dim)),
                    Span::styled(
                        fit_left(w, (inner.width as usize).saturating_sub(4)),
                        Style::new().fg(c),
                    ),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(rows), inner);
    };
    list(f, words, "top words", &d.words_top, false);
    list(f, ment, "most mentioned", &d.mentioned, true);
}

fn draw_picker(f: &mut Frame, app: &mut App) {
    if app.theme_picker.is_none() {
        return;
    }
    let all = theme::all();
    let rect = centered(f.area(), 46, all.len() as u16 + 4);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t().accent2))
        .title(Line::from(vec![Span::raw(" "), title("themes")]))
        .title_bottom(Line::from(vec![
            Span::raw(" "),
            chip("Up/Down", t().accent, t().overlay),
            Span::styled(" try  ", Style::new().fg(t().dim)),
            chip("Enter", t().accent, t().overlay),
            Span::styled(" keep  ", Style::new().fg(t().dim)),
            chip("Esc", t().accent, t().overlay),
            Span::styled(" back ", Style::new().fg(t().dim)),
        ]))
        .padding(Padding::new(1, 1, 1, 0))
        .style(Style::new().bg(t().surface).fg(t().fg));
    let inner = block.inner(rect);
    lift(f, rect, false);
    f.render_widget(block, rect);
    let cur = theme::index();
    for (i, th) in all.iter().enumerate() {
        let y = inner.y + i as u16;
        if y >= inner.bottom() {
            break;
        }
        let on = i == cur;
        let mut spans = vec![
            Span::styled(if on { " ▶ " } else { "   " }, Style::new().fg(th.accent)),
            Span::styled(format!("{} ", th.glyph), Style::new().fg(th.accent2)),
            Span::styled(
                format!("{:<22}", th.name),
                if on {
                    Style::new().fg(th.bright).bold()
                } else {
                    Style::new().fg(th.fg)
                },
            ),
        ];
        for c in [th.accent, th.accent2, th.success, th.warning, th.error] {
            spans.push(Span::styled("● ", Style::new().fg(c)));
        }
        let line = Line::from(spans).style(Style::new().bg(th.bg));
        f.render_widget(
            line,
            Rect {
                y,
                height: 1,
                ..inner
            },
        );
    }
    app.menu_rect = Some(Rect {
        height: (all.len() as u16).min(inner.height),
        ..inner
    });
}

fn draw_viewer(f: &mut Frame, app: &mut App) {
    let font = app.font_size();
    let area = f.area();
    let key = |k: &'static str, what: &'static str| {
        [
            chip(k, t().accent, t().overlay),
            Span::styled(format!(" {what}  "), Style::new().fg(t().dim)),
        ]
    };
    let (url, size, label, keys, proto) = if app.video_full
        && let Some(p) = app.player.as_mut()
    {
        let label = if p.paused { "video · paused" } else { "video" };
        let keys = [
            key("Space", "pause"),
            key("m", "mpv with sound"),
            key("o", "browser"),
            key("Esc", "back"),
            key("q", "stop"),
        ]
        .concat();
        let Some(frame) = p.frame.as_mut() else {
            return;
        };
        (
            p.url.clone(),
            (video::FRAME_W, video::FRAME_H),
            label.to_string(),
            keys,
            frame,
        )
    } else if let Some(v) = app.viewer.as_mut() {
        let keys = [key("←/→", "more"), key("o", "browser"), key("Esc", "close")].concat();
        (
            v.url.clone(),
            v.size,
            format!("image {} / {}", v.index + 1, v.items.len().max(1)),
            keys,
            &mut v.proto,
        )
    } else {
        return;
    };
    let mut bottom = vec![Span::raw(" ")];
    bottom.extend(keys);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t().accent2))
        .title(Line::from(vec![
            title(&label),
            Span::styled(
                format!(
                    " {} ",
                    fit_left(
                        &url,
                        (area.width as usize).saturating_sub(label.width() + 10)
                    )
                ),
                Style::new().fg(t().dim),
            ),
        ]))
        .title_bottom(Line::from(bottom))
        .padding(Padding::uniform(1))
        .style(Style::new().bg(t().bg).fg(t().fg));
    let inner = block.inner(area);
    f.render_widget(Clear, area);
    f.render_widget(block, area);
    let (w, h) = fit_cells(size, (inner.width, inner.height), font);
    let slot = Rect {
        x: inner.x + inner.width.saturating_sub(w) / 2,
        y: inner.y + inner.height.saturating_sub(h) / 2,
        width: w,
        height: h,
    };
    f.render_stateful_widget(
        StatefulImage::default().resize(Resize::Scale(Some(FilterType::Triangle))),
        slot,
        proto,
    );
}

// The text with the query marked, when lowercase keeps the byte positions.
fn marked(text: &str, q: &str, w: usize) -> Vec<Span<'static>> {
    let text = fit_left(text, w);
    let lower = text.to_lowercase();
    let q = q.to_lowercase();
    let at = (lower.len() == text.len() && !q.is_empty())
        .then(|| lower.find(&q))
        .flatten();
    match at {
        Some(i) => vec![
            Span::styled(text[..i].to_string(), Style::new().fg(t().fg)),
            Span::styled(
                text[i..i + q.len()].to_string(),
                Style::new().fg(t().bg).bg(t().warning).bold(),
            ),
            Span::styled(text[i + q.len()..].to_string(), Style::new().fg(t().fg)),
        ],
        None => vec![Span::styled(text, Style::new().fg(t().fg))],
    }
}

// C-f: the hits, newest first, two rows each. Enter or a click jumps to the line.
fn draw_search(f: &mut Frame, app: &mut App) {
    let Some(s) = &app.search else { return };
    let (query, all, sel) = (s.query.clone(), s.all, s.sel);
    let hits = app.search_hits();
    let area = f.area();
    let h = (hits.len() as u16 * 2 + 6)
        .max(8)
        .min(area.height.saturating_sub(4));
    let rect = centered(area, 96, h);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t().accent2))
        .title(Line::from(vec![Span::raw(" "), title("search")]))
        .title_bottom(Line::from(vec![
            Span::raw(" "),
            chip("Tab", t().accent, t().overlay),
            Span::styled(
                if all {
                    " all buffers  "
                } else {
                    " this buffer  "
                },
                Style::new().fg(t().dim),
            ),
            chip("Enter", t().accent, t().overlay),
            Span::styled(" jump  ", Style::new().fg(t().dim)),
            chip("Esc", t().accent, t().overlay),
            Span::styled(" close ", Style::new().fg(t().dim)),
        ]))
        .padding(Padding::new(1, 1, 1, 0))
        .style(Style::new().bg(t().surface).fg(t().fg));
    let inner = block.inner(rect);
    lift(f, rect, true);
    f.render_widget(block, rect);
    let input = Line::from(vec![
        Span::styled("⌕ ", Style::new().fg(t().accent2).bold()),
        if query.is_empty() {
            Span::styled("type to search", Style::new().fg(t().dim).italic())
        } else {
            Span::styled(query.clone(), Style::new().fg(t().bright).bold())
        },
        Span::styled(format!("   {} hits", hits.len()), Style::new().fg(t().dim)),
    ]);
    f.render_widget(input, Rect { height: 1, ..inner });
    let x = inner.x + 2 + query.width() as u16;
    f.set_cursor_position((x.min(inner.right()), inner.y));
    let list = Rect {
        y: inner.y + 2,
        height: inner.height.saturating_sub(2),
        ..inner
    };
    let width = list.width as usize;
    let now = Local::now().timestamp();
    for (i, hit) in hits.iter().enumerate() {
        let y = list.y + i as u16 * 2;
        if y + 1 >= list.bottom() {
            break;
        }
        let on = i == sel;
        let head = Line::from(vec![
            Span::styled(if on { "▶ " } else { "  " }, Style::new().fg(t().accent)),
            Span::styled(
                format!("{} ", hit.name),
                Style::new().fg(t().accent2).bold(),
            ),
            Span::styled(hit.nick.clone(), Style::new().fg(nick_color(&hit.nick))),
            Span::styled(
                format!(" · {}", age(now - hit.time)),
                Style::new().fg(t().dim),
            ),
        ]);
        let mut text = vec![Span::raw("  ")];
        text.extend(marked(&hit.message, &query, width.saturating_sub(2)));
        let rows = Paragraph::new(vec![head, Line::from(text)]);
        let rows = if on {
            rows.style(Style::new().bg(t().overlay))
        } else {
            rows
        };
        f.render_widget(
            rows,
            Rect {
                y,
                height: 2,
                ..list
            },
        );
    }
    app.menu_rect = Some(Rect {
        height: (hits.len() as u16 * 2).min(list.height),
        ..list
    });
}

fn draw_switcher(f: &mut Frame, app: &mut App) {
    let Some(sw) = &app.switcher else { return };
    let hits = app.switcher_hits();
    let rect = centered(f.area(), 56, hits.len() as u16 + 6);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t().accent2))
        .title(Line::from(vec![Span::raw(" "), title("jump to")]))
        .title_bottom(Line::from(vec![
            Span::raw(" "),
            chip("Up/Down", t().accent, t().overlay),
            Span::styled(" pick  ", Style::new().fg(t().dim)),
            chip("Enter", t().accent, t().overlay),
            Span::styled(" open  ", Style::new().fg(t().dim)),
            chip("Esc", t().accent, t().overlay),
            Span::styled(" close ", Style::new().fg(t().dim)),
        ]))
        .padding(Padding::new(1, 1, 1, 0))
        .style(Style::new().bg(t().surface).fg(t().fg));
    let inner = block.inner(rect);
    lift(f, rect, true);
    f.render_widget(block, rect);
    let input = Line::from(vec![
        Span::styled("› ", Style::new().fg(t().accent2).bold()),
        if sw.query.is_empty() {
            Span::styled("type a part of a name", Style::new().fg(t().dim).italic())
        } else {
            Span::styled(sw.query.clone(), Style::new().fg(t().bright).bold())
        },
    ]);
    f.render_widget(input, Rect { height: 1, ..inner });
    let list = Rect {
        y: inner.y + 2,
        height: inner.height.saturating_sub(2),
        ..inner
    };
    let width = list.width as usize;
    for (i, b) in hits.iter().enumerate() {
        let y = list.y + i as u16;
        if y >= list.bottom() {
            break;
        }
        let on = i == sw.sel;
        let badge = if b.highlights > 0 {
            chip(b.highlights.to_string(), t().bg, t().warning)
        } else if b.unread > 0 {
            chip(b.unread.to_string(), t().fg, t().overlay)
        } else {
            Span::raw("")
        };
        let kind = match b.kind.as_str() {
            "channel" => "channel",
            "private" => "message",
            _ => "buffer",
        };
        let name = fit_left(b.name(), width.saturating_sub(16 + badge.width()));
        let pad = width.saturating_sub(2 + name.width() + kind.len() + 1 + badge.width());
        let line = Line::from(vec![
            Span::styled(if on { "▶ " } else { "  " }, Style::new().fg(t().accent)),
            Span::styled(
                name,
                if on {
                    Style::new().fg(t().bright).bold()
                } else {
                    Style::new().fg(t().fg)
                },
            ),
            Span::raw(" ".repeat(pad)),
            Span::styled(format!("{kind} "), Style::new().fg(t().dim)),
            badge,
        ]);
        let line = if on {
            line.style(Style::new().bg(t().overlay))
        } else {
            line
        };
        f.render_widget(
            line,
            Rect {
                y,
                height: 1,
                ..list
            },
        );
    }
    let x = inner.x + 2 + sw.query.width() as u16;
    f.set_cursor_position((x.min(inner.right()), inner.y));
    app.menu_rect = Some(Rect {
        height: (hits.len() as u16).min(list.height),
        ..list
    });
}

// The cells of the largest area with the aspect of the image that fits into the cells.
pub fn fit_cells((iw, ih): (u32, u32), (w, h): (u16, u16), font: FontSize) -> (u16, u16) {
    let (fw, fh) = (font.width.max(1) as f64, font.height.max(1) as f64);
    let (iw, ih) = (iw.max(1) as f64, ih.max(1) as f64);
    let s = (w as f64 * fw / iw).min(h as f64 * fh / ih);
    let cw = ((iw * s / fw).floor() as u16).clamp(1, w.max(1));
    let ch = ((ih * s / fh).floor() as u16).clamp(1, h.max(1));
    (cw.min(w), ch.min(h))
}

// One shell for each size: channels at the left, the chat with its composer in the middle and
// the panels of [ui] panels at the right, as in Slack. Small windows keep only the chat.
fn draw_main(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.compact = app.ui.minimal || area.width < COMPACT_W || area.height < COMPACT_H;
    let compact = app.compact && app.settings.is_none();
    let (head, stats, body, footer) = if compact {
        f.render_widget(Block::new().style(Style::new().bg(t().bg)), area);
        // A row of air under the header, with a hairline in the color of the header as its edge.
        let head_h = u16::from(area.height >= 20);
        // An empty row at the bottom, so the input does not touch the edge of the window.
        let [head, air, body, _] = Layout::vertical([
            Constraint::Length(head_h),
            Constraint::Length(head_h),
            Constraint::Fill(1),
            Constraint::Length(u16::from(area.height >= 12)),
        ])
        .areas(area);
        half(f, air, "▔", t().surface);
        (head, Rect::default(), body, Rect::default())
    } else {
        f.render_widget(Block::new().style(Style::new().bg(t().surface)), area);
        let area = Rect {
            x: area.x + 1,
            width: area.width.saturating_sub(2),
            ..area
        };
        let stats_h = if app.ui.stats && app.settings.is_none() && area.height >= 30 {
            3
        } else {
            0
        };
        let [head, _, stats, _, body, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(stats_h),
            Constraint::Length(u16::from(stats_h > 0)),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);
        (head, stats, body, footer)
    };
    if head.height > 0 {
        if compact {
            f.render_widget(Block::new().style(Style::new().bg(t().surface)), head);
        }
        let bar = Rect {
            x: head.x + 1,
            width: head.width.saturating_sub(2),
            ..head
        };
        draw_header(f, app, bar);
        menu_button(f, app, bar.x, bar.y);
    }
    if stats.height > 0
        && let Some(b) = app.buffer()
    {
        draw_stats(f, b, stats);
        app.hits.push((stats, Target::View("daily")));
    }
    if footer.height > 0 {
        draw_footer(f, app, footer);
    }
    if app.settings.is_some() {
        draw_settings(f, app, body);
        return;
    }
    if app.daily.is_some() {
        app.buffer_hits.clear();
        draw_daily(f, app, body);
        return;
    }
    if app.gallery {
        app.buffer_hits.clear();
        draw_images(f, app, body, None, "gallery");
        closer(f, app, body, "gallery");
        return;
    }
    if app.profile.is_some() {
        app.buffer_hits.clear();
        draw_profile(f, app, body);
        if head.height == 0 {
            menu_button(
                f,
                app,
                body.right().saturating_sub(2),
                body.bottom().saturating_sub(1),
            );
        }
        return;
    }
    app.body = body;
    let list_w = if app.ui.buffer_list && !compact {
        app.ui.list_width.max(16).min(body.width / 3)
    } else {
        0
    };
    let side_w = if app.ui.side_width > 0 {
        app.ui.side_width.max(28).min(body.width * 6 / 10)
    } else {
        (body.width * 3 / 10).clamp(34, 62)
    };
    let min_chat = if compact { 70 } else { 50 };
    // The sidebar gets narrower to fit, down to 28 columns, before it hides.
    let room = body.width.saturating_sub(list_w + min_chat);
    let side_w = side_w.min(room);
    let side = app.ui.side_panels && !app.ui.panels.is_empty() && side_w >= 28;
    SIDE.set(side);
    app.side_shown = side;
    let [list, center, right] = Layout::horizontal([
        Constraint::Length(list_w),
        Constraint::Fill(1),
        Constraint::Length(if side { side_w } else { 0 }),
    ])
    .spacing(if compact { 2 } else { 1 })
    .areas(body);
    let input_h = input_height(app, center.width);
    let [chat, gap, strip, input] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(u16::from(!app.transfers.is_empty())),
        Constraint::Length(input_h),
    ])
    .areas(center);
    let _ = gap;
    draw_transfers(f, app, strip);
    let _ = gap;
    if list_w > 0 {
        let hits = draw_buffers(f, app, list);
        app.buffer_hits = hits;
        closer(f, app, list, "list");
        let edge = Rect {
            x: list.right(),
            width: 1,
            ..list
        };
        grip(f, app, edge, Drag::List);
    } else {
        app.buffer_hits.clear();
    }
    if side {
        let edge = Rect {
            x: right.x.saturating_sub(1),
            width: 1,
            ..right
        };
        grip(f, app, edge, Drag::Side);
    }
    draw_chat(f, app, chat);
    if side {
        draw_sidebar(f, app, right);
    }
    draw_input(f, app, input);
    if head.height == 0 {
        menu_button(f, app, input.right().saturating_sub(2), input.y);
    }
}

// The cells of a drag selection, in reverse colors.
fn draw_selection(f: &mut Frame, app: &App) {
    let Some((a, b)) = app.selection else { return };
    let (a, b) = if (a.y, a.x) <= (b.y, b.x) {
        (a, b)
    } else {
        (b, a)
    };
    let area = app.chat_rect;
    let style = Style::new().fg(t().bg).bg(t().accent2);
    for y in a.y..=b.y {
        let x0 = if y == a.y { a.x } else { area.x };
        let x1 = if y == b.y { b.x + 1 } else { area.right() };
        for x in x0..x1 {
            if let Some(c) = f.buffer_mut().cell_mut((x, y)) {
                c.set_style(style);
            }
        }
    }
}

// A row of one block glyph in color c on the chat background, as an edge or a padding.
fn half(f: &mut Frame, area: Rect, glyph: &str, c: Color) {
    if area.height == 0 {
        return;
    }
    let row = glyph.repeat(area.width as usize);
    f.buffer_mut()
        .set_string(area.x, area.y, row, Style::new().fg(c).bg(t().bg));
}

// A dotted grip in the middle of an edge that a drag moves.
fn grip(f: &mut Frame, app: &mut App, edge: Rect, d: Drag) {
    let held = app.drag.as_ref() == Some(&d);
    // The grip of a title row shows only while it is dragged.
    if !held && matches!(d, Drag::Panel(_)) {
        app.edges.push((edge, d));
        return;
    }
    let color = if held { t().accent } else { t().line };
    let (x, y, g) = if edge.width == 1 {
        (edge.x, edge.y + edge.height / 2, "⋮")
    } else {
        (edge.x + edge.width / 2, edge.y, "⋯")
    };
    if edge.width > 0 && edge.height > 0 {
        f.buffer_mut()
            .set_string(x, y, g, Style::new().fg(color).bold());
    }
    app.edges.push((edge, d));
}

// The close button at the right of the title of a panel.
fn closer(f: &mut Frame, app: &mut App, area: Rect, name: &str) {
    if area.width < 8 {
        return;
    }
    let r = Rect {
        x: area.right() - 4,
        y: area.y,
        width: 3,
        height: 1,
    };
    f.buffer_mut()
        .set_string(r.x, r.y, " × ", Style::new().fg(t().dim).bg(t().bg));
    app.closers.push((r, name.to_string()));
}

// The panels of [ui] panels, top to bottom. Each one has a close button, a title to drag it to
// another place, and an edge under it to drag for its height.
fn draw_sidebar(f: &mut Frame, app: &mut App, area: Rect) {
    let panels: Vec<String> = app
        .ui
        .panels
        .iter()
        .filter(|p| PANELS.contains(&p.as_str()))
        .cloned()
        .collect();
    let constraints: Vec<Constraint> = panels
        .iter()
        .map(|p| Constraint::Fill(panel_size(&app.ui, p)))
        .collect();
    // The sections share one box: the last row is its bottom border.
    let stack = Rect {
        height: area.height.saturating_sub(1),
        ..area
    };
    let areas = Layout::vertical(constraints).split(stack);
    SECTION.with(|s| s.set(true));
    for (p, a) in panels.iter().zip(areas.iter()) {
        match p.as_str() {
            "images" => draw_gallery(f, app, *a),
            "links" => draw_links(f, app, *a),
            "mentions" => draw_mentions(f, app, *a),
            "nicks" => {
                let len = app.buffer().map_or(0, |b| b.nicks.len());
                let skip = scroll_of(app, "nicks", *a, len);
                if let Some(b) = app.buffer() {
                    let rows = draw_nicks(f, b, app.nick_filter.as_deref(), *a, skip);
                    app.nick_hits.extend(rows);
                }
            }
            _ => {
                if let Some(b) = app.buffer() {
                    draw_side_stats(f, b, *a);
                }
                let body = Rect {
                    y: a.y + 1,
                    height: a.height.saturating_sub(1),
                    ..*a
                };
                app.hits.push((body, Target::View("daily")));
            }
        }
        if app.drag == Some(Drag::Move(p.clone())) {
            let b = Block::new()
                .borders(Borders::TOP)
                .border_style(Style::new().fg(t().accent).bold());
            f.render_widget(b, *a);
        }
        closer(f, app, *a, p);
        if p == "images" && a.width >= 12 {
            let r = Rect {
                x: a.right() - 7,
                y: a.y,
                width: 3,
                height: 1,
            };
            f.buffer_mut()
                .set_string(r.x, r.y, " ▦ ", Style::new().fg(t().accent).bg(t().bg));
            app.closers.push((r, "gallery:open".to_string()));
        }
        app.panel_rects.push((*a, p.clone()));
    }
    SECTION.with(|s| s.set(false));
    // A joint where a section starts under another, and the bottom of the box.
    let line = Style::new().fg(t().line);
    let buf = f.buffer_mut();
    let right = area.right().saturating_sub(1);
    for a in areas.iter().skip(1) {
        buf.set_string(area.x, a.y, "├", line);
        buf.set_string(right, a.y, "┤", line);
    }
    let bottom = area.bottom().saturating_sub(1);
    buf.set_string(area.x, bottom, "╰", line);
    buf.set_string(right, bottom, "╯", line);
    for x in area.x + 1..right {
        buf.set_string(x, bottom, "─", line);
    }
    // The title row of a panel: a drag on the name moves the panel, a drag on the rest of the
    // row moves the edge above it. The first panel has no edge above it.
    const NAME_W: u16 = 14;
    for (i, a) in areas.iter().enumerate() {
        let name = &panels[i];
        let title = Rect {
            height: 1,
            width: if i == 0 {
                a.width.saturating_sub(4)
            } else {
                NAME_W.min(a.width)
            },
            ..*a
        };
        app.edges.push((title, Drag::Move(name.clone())));
        if i > 0 {
            let edge = Rect {
                x: a.x + NAME_W,
                width: a.width.saturating_sub(NAME_W + 4),
                height: 1,
                ..*a
            };
            grip(f, app, edge, Drag::Panel(i - 1));
        }
    }
}

fn draw_header(f: &mut Frame, app: &mut App, area: Rect) {
    let (name, icon) = app.identity();
    let mut left = vec![Span::raw("   ")];
    left.extend(gradient(&name, t().accent, t().accent2));
    left.push(Span::styled(
        format!(" {icon} "),
        Style::new().fg(t().accent2),
    ));
    let topic = app
        .buffer()
        .map(|b| b.title.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty());
    let topic_x = area.x + Line::from(left.clone()).width() as u16 + 1;
    if let Some(s) = &topic {
        let g = t().glyph;
        left.push(Span::styled(format!(" {g} "), Style::new().fg(t().accent)));
        left.extend(rainbow(s));
    }
    let (dot, label) = match &app.conn {
        Conn::Connecting => (t().warning, "connecting".to_string()),
        Conn::Up(_) => (t().success, "connected".to_string()),
        Conn::Down(r) => (t().error, format!("down: {r}")),
    };
    let right = Line::from(vec![
        Span::styled("● ", Style::new().fg(dot)),
        Span::styled(format!("{label}  "), Style::new().fg(t().soft)),
        chip(Local::now().format("%H:%M").to_string(), t().bg, t().accent),
    ])
    .right_aligned();
    let right_w = right.width() as u16;
    // The tabs of the pages.
    // From 110 columns a tab has its icon and its name, from 70 only its icon. The topic gives
    // way first.
    let named = area.width >= 110;
    let label = |icon: &str, name: &str| {
        if named {
            format!("{icon} {name}")
        } else {
            icon.to_string()
        }
    };
    let mut tabs: Vec<(String, &'static str)> = vec![
        (label(crate::icons::channel(), "chat"), "chat"),
        (label(crate::icons::image(), "gallery"), "gallery"),
        (label(crate::icons::stats(), "daily"), "daily"),
    ];
    if let Some(p) = &app.profile {
        tabs.push((label(crate::icons::nick(&t().name), &p.nick), "profile"));
    }
    let tabs_w: u16 = tabs.iter().map(|(s, _)| s.width() as u16 + 3).sum();
    let tabs_w = if area.width >= 70 { tabs_w } else { 0 };
    let [l, tb, r] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(tabs_w),
        Constraint::Length(right_w.min(area.width / 2 + 20)),
    ])
    .spacing(2)
    .areas(area);
    if tb.width > 0 {
        let now = app.view();
        let mut x = tb.x;
        for (label, v) in tabs {
            let w = label.width() as u16 + 2;
            let r = Rect { x, width: w, ..tb };
            f.render_widget(Line::from(tab(&label, v == now)), r);
            app.hits.push((r, Target::View(v)));
            // In minimal mode the active tab runs into the page under it.
            if v == now && app.compact && r.bottom() < f.area().bottom() {
                let buf = f.buffer_mut();
                for cx in r.left()..r.right().min(buf.area.right()) {
                    let c = &mut buf[(cx, r.y + 1)];
                    c.set_symbol(" ");
                    c.set_bg(t().bg);
                }
            }
            x += w + 1;
        }
    }
    let end = l.x + Line::from(left.clone()).width() as u16;
    f.render_widget(Paragraph::new(Line::from(left)), l);
    f.render_widget(Paragraph::new(right), r);
    if topic.is_some() && topic_x < l.right() {
        let hit = Rect {
            x: topic_x,
            y: l.y,
            width: end.min(l.right()) - topic_x,
            height: 1,
        };
        app.hits.push((hit, Target::Topic));
    }
}

// A link as a search result: the address, the title, the facts and the text, then each post of
// it in the buffer with the replies after it. A click on a post jumps to it in the chat.
fn draw_link_info(f: &mut Frame, app: &mut App) {
    app.info_hits.clear();
    app.info_rect = None;
    let Some(url) = app.link_info.clone() else {
        return;
    };
    let Some(b) = app.buffer() else {
        app.link_info = None;
        return;
    };
    let area = f.area();
    let w = 96.min(area.width.saturating_sub(4)).max(30);
    let iw = w.saturating_sub(6) as usize;
    let card = match app.previews.get(&url) {
        Some(Preview::Card(c)) => Some(c.card.clone()),
        _ => None,
    };
    let small = match app.previews.get(&url) {
        Some(Preview::Card(c)) => c
            .thumb
            .as_ref()
            .and_then(|t| t.mini.as_ref())
            .map(|m| (m.cols, m.rows)),
        _ => None,
    };
    let gap = small.map_or(0, |(c, _)| c as usize + 2);
    let tw = iw.saturating_sub(gap).max(10);
    // (row, what a click on it does)
    let mut rows: Vec<(Line<'static>, Option<InfoHit>)> = Vec::new();
    let shown = url
        .split_once("://")
        .map_or(url.as_str(), |(_, r)| r)
        .trim_end_matches('/');
    let shown = shown.strip_prefix("www.").unwrap_or(shown);
    let (host, path) = shown.split_at(shown.find('/').unwrap_or(shown.len()));
    let crumbs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut addr = vec![
        Span::styled(
            format!(
                "{} ",
                crate::icons::site(&url, card.as_ref().is_some_and(|c| c.video))
            ),
            Style::new().fg(t().accent),
        ),
        Span::styled(host.to_string(), Style::new().fg(t().success).bold()),
    ];
    for c in crumbs.iter().take(4) {
        addr.push(Span::styled(" › ", Style::new().fg(t().dim)));
        addr.push(Span::styled(c.to_string(), Style::new().fg(t().soft)));
    }
    let addr = fit_spans(addr, tw);
    rows.push((Line::from(addr), Some(InfoHit::Open)));
    let title_text = card
        .as_ref()
        .map(|c| c.title.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| shown.to_string());
    for r in wrap(&title_text, tw).into_iter().take(2) {
        rows.push((
            Line::from(Span::styled(
                title_text[r].to_string(),
                Style::new().fg(t().accent).bold().underlined(),
            )),
            Some(InfoHit::Open),
        ));
    }
    if let Some(c) = &card {
        let mut facts = vec![Span::styled(
            c.site.clone(),
            Style::new().fg(t().accent2).bold(),
        )];
        for m in card_meta(c) {
            facts.push(Span::styled(format!(" · {m}"), Style::new().fg(t().dim)));
        }
        rows.push((Line::from(fit_spans(facts, tw)), None));
        for r in wrap(&c.text, tw).into_iter().take(5) {
            rows.push((
                Line::from(Span::styled(
                    c.text[r].to_string(),
                    Style::new().fg(t().soft),
                )),
                None,
            ));
        }
    } else {
        let state = match app.previews.get(&url) {
            Some(Preview::Loading) => "loading the page",
            _ => "no preview of this page",
        };
        rows.push((
            Line::from(Span::styled(state, Style::new().fg(t().dim).italic())),
            None,
        ));
    }
    while rows.len() < small.map_or(0, |(_, r)| r) {
        rows.push((Line::default(), None));
    }
    rows.push((Line::default(), None));
    // The posts of the link, newest first, each with the lines that came in the 15 minutes
    // after it.
    let now = Local::now().timestamp();
    let posts: Vec<usize> = b
        .lines
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, l)| l.urls.iter().any(|r| l.message[r.clone()] == url))
        .map(|(i, _)| i)
        .take(5)
        .collect();
    rows.push((
        Line::from(vec![
            title("discussion"),
            Span::styled(
                match posts.len() {
                    1 => "posted once".to_string(),
                    n => format!("posted {n} times"),
                },
                Style::new().fg(t().dim),
            ),
        ]),
        None,
    ));
    for (n, &i) in posts.iter().enumerate() {
        let l = &b.lines[i];
        let who = nick_of(l);
        let jump = InfoHit::Jump(l.time, l.message.clone());
        rows.push((
            Line::from(vec![
                chip((n + 1).to_string(), t().bg, t().accent2),
                Span::raw(" "),
                Span::styled(who.clone(), Style::new().fg(nick_color(&who)).bold()),
                Span::styled(
                    format!("  {} · {} ago", clock(l.time), age(now - l.time)),
                    Style::new().fg(t().dim),
                ),
            ]),
            Some(jump.clone()),
        ));
        let text = l.message.replace(url.as_str(), "🔗");
        let text = text.trim();
        if !text.is_empty() && text != "🔗" {
            rows.push((
                Line::from(vec![
                    Span::raw("    "),
                    Span::styled(
                        fit_left(text, iw.saturating_sub(4)),
                        Style::new().fg(t().fg),
                    ),
                ]),
                Some(jump.clone()),
            ));
        }
        let replies = b.lines[i + 1..]
            .iter()
            .filter(|r| matches!(r.kind, Kind::Msg | Kind::Action))
            .take_while(|r| r.time - l.time <= 900)
            .take(4);
        for r in replies {
            let rn = nick_of(r);
            rows.push((
                Line::from(vec![
                    Span::styled("    ↳ ", Style::new().fg(t().line)),
                    Span::styled(rn.clone(), Style::new().fg(nick_color(&rn))),
                    Span::styled(
                        format!(
                            " {}",
                            fit_left(&r.message, iw.saturating_sub(8 + rn.width()))
                        ),
                        Style::new().fg(t().soft),
                    ),
                ]),
                Some(InfoHit::Jump(r.time, r.message.clone())),
            ));
        }
    }
    let h = (rows.len() as u16 + 4).min(area.height.saturating_sub(2));
    let rect = centered(area, w, h);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(Line::from(vec![
            Span::raw(" "),
            Span::styled(format!("{} ", t().glyph), Style::new().fg(t().accent)),
            title("link"),
        ]))
        .title_bottom(
            Line::from(vec![
                Span::styled(" o ", Style::new().fg(t().accent).bold()),
                Span::styled("open  ", Style::new().fg(t().dim)),
                Span::styled("y ", Style::new().fg(t().accent).bold()),
                Span::styled("copy  ", Style::new().fg(t().dim)),
                Span::styled("j 1-5 ", Style::new().fg(t().accent).bold()),
                Span::styled("jump  ", Style::new().fg(t().dim)),
                Span::styled("Esc ", Style::new().fg(t().accent).bold()),
                Span::styled("close ", Style::new().fg(t().dim)),
            ])
            .right_aligned(),
        )
        .padding(Padding::new(2, 2, 1, 1))
        .border_style(Style::new().fg(t().accent2))
        .style(Style::new().bg(t().surface).fg(t().fg));
    let inner = block.inner(rect);
    lift(f, rect, true);
    let hits: Vec<(Rect, InfoHit)> = rows
        .iter()
        .enumerate()
        .filter(|(i, _)| (*i as u16) < inner.height)
        .filter_map(|(i, (_, h))| {
            h.clone().map(|h| {
                (
                    Rect {
                        y: inner.y + i as u16,
                        height: 1,
                        ..inner
                    },
                    h,
                )
            })
        })
        .collect();
    f.render_widget(
        Paragraph::new(rows.into_iter().map(|(l, _)| l).collect::<Vec<_>>()).block(block),
        rect,
    );
    if let Some((c, r)) = small
        && let Some(m) = app
            .previews
            .get_mut(&url)
            .and_then(Preview::thumb_mut)
            .and_then(|t| t.mini.as_mut())
    {
        let slot = Rect {
            x: inner.right().saturating_sub(c),
            y: inner.y,
            width: c.min(inner.width),
            height: (r as u16).min(inner.height),
        };
        f.render_stateful_widget(StatefulImage::default(), slot, &mut m.proto);
        DRAWN.with_borrow_mut(|d| d.push(slot));
    }
    app.info_hits = hits;
    app.info_rect = Some(rect);
}

// The spans cut to w cells.
fn fit_spans(spans: Vec<Span<'static>>, w: usize) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    let mut left = w;
    for s in spans {
        let sw = s.width();
        if sw <= left {
            left -= sw;
            out.push(s);
        } else {
            out.push(Span::styled(fit_left(&s.content, left), s.style));
            break;
        }
    }
    out
}

// The full topic, then the changes of the topic, newest first.
fn draw_topic(f: &mut Frame, app: &mut App) {
    if !app.topic_view {
        return;
    }
    let Some(b) = app.buffer() else {
        app.topic_view = false;
        return;
    };
    let area = f.area();
    let w = 92.min(area.width.saturating_sub(4)).max(20);
    let inner_w = w.saturating_sub(6) as usize;
    let mut rows: Vec<Line> = Vec::new();
    let topic = b.title.split_whitespace().collect::<Vec<_>>().join(" ");
    if topic.is_empty() {
        rows.push(Line::from(Span::styled(
            "no topic",
            Style::new().fg(t().dim).italic(),
        )));
    }
    match &app.topic_edit {
        // The edited text on an input field, with a block cursor.
        Some((text, cur)) => {
            let field = Style::new().fg(t().bright).bg(t().overlay);
            let mut chars: Vec<String> = text.chars().map(String::from).collect();
            chars.push(" ".to_string());
            let mut row: Vec<Span> = Vec::new();
            let mut w = 0;
            for (i, c) in chars.into_iter().enumerate() {
                let st = if i == *cur {
                    field.add_modifier(Modifier::REVERSED)
                } else {
                    field
                };
                let sp = Span::styled(c, st);
                if w + sp.width() > inner_w {
                    row.push(Span::styled(" ".repeat(inner_w - w), field));
                    rows.push(Line::from(std::mem::take(&mut row)));
                    w = 0;
                }
                w += sp.width();
                row.push(sp);
            }
            row.push(Span::styled(" ".repeat(inner_w.saturating_sub(w)), field));
            rows.push(Line::from(row));
        }
        None => {
            for r in wrap(&topic, inner_w) {
                rows.push(Line::from(rainbow(&topic[r])).style(Style::new().bold()));
            }
        }
    }
    rows.push(Line::default());
    let changes: Vec<&model::Line> = b.lines.iter().rev().filter(|l| l.topic).collect();
    rows.push(Line::from(vec![
        title("history"),
        Span::styled(
            format!("{} changes", changes.len()),
            Style::new().fg(t().dim),
        ),
    ]));
    if changes.is_empty() {
        rows.push(Line::from(Span::styled(
            "no changes in the backlog",
            Style::new().fg(t().dim).italic(),
        )));
    }
    for l in changes {
        let when = Local
            .timestamp_opt(l.time, 0)
            .single()
            .map_or_else(String::new, |t| t.format("%Y-%m-%d %H:%M").to_string());
        let who = l
            .message
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_string();
        let head = format!("{when}  ");
        let text_w = inner_w.saturating_sub(head.width()).max(10);
        for (i, r) in wrap(&l.message, text_w).into_iter().enumerate() {
            let lead = if i == 0 {
                Span::styled(head.clone(), Style::new().fg(t().dim))
            } else {
                Span::raw(" ".repeat(head.width()))
            };
            let text = &l.message[r];
            let mut v = vec![lead];
            match text.strip_prefix(who.as_str()).filter(|_| i == 0) {
                Some(rest) => {
                    v.push(Span::styled(
                        who.clone(),
                        Style::new().fg(nick_color(&who)).bold(),
                    ));
                    v.push(Span::styled(rest.to_string(), Style::new().fg(t().soft)));
                }
                None => v.push(Span::styled(text.to_string(), Style::new().fg(t().soft))),
            }
            rows.push(Line::from(v));
        }
    }
    let h = (rows.len() as u16 + 4).min(area.height.saturating_sub(2));
    let rect = centered(area, w, h);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(Line::from(vec![
            Span::raw(" "),
            Span::styled(format!("{} ", t().glyph), Style::new().fg(t().accent)),
            title(&format!("topic of {}", b.name())),
        ]))
        .title_bottom(
            Line::from(if app.topic_edit.is_some() {
                vec![
                    Span::styled(" Enter ", Style::new().fg(t().accent).bold()),
                    Span::styled("set the topic  ", Style::new().fg(t().dim)),
                    Span::styled("Esc ", Style::new().fg(t().accent).bold()),
                    Span::styled("stop editing ", Style::new().fg(t().dim)),
                ]
            } else {
                vec![
                    Span::styled(" e ", Style::new().fg(t().accent).bold()),
                    Span::styled("or a click edits  ", Style::new().fg(t().dim)),
                    Span::styled("any other key ", Style::new().fg(t().accent).bold()),
                    Span::styled("closes ", Style::new().fg(t().dim)),
                ]
            })
            .right_aligned(),
        )
        .padding(Padding::new(2, 2, 1, 1))
        .border_style(Style::new().fg(t().accent2))
        .style(Style::new().bg(t().surface).fg(t().fg));
    lift(f, rect, true);
    f.render_widget(Paragraph::new(rows).block(block), rect);
    app.info_rect = Some(rect);
}

pub struct Stats {
    pub msgs: usize,
    pub active: usize,
    pub links: usize,
    pub rate: Vec<u64>,
}

const BUCKET: i64 = 5 * 60;
const BUCKETS: usize = 36;

pub fn stats(b: &Buffer, now: i64) -> Stats {
    let talk = |l: &&model::Line| matches!(l.kind, Kind::Msg | Kind::Action);
    let hour: Vec<&model::Line> = b
        .lines
        .iter()
        .filter(talk)
        .filter(|l| l.time >= now - 3600)
        .collect();
    let active: HashSet<&str> = hour.iter().filter_map(|l| l.nick.as_deref()).collect();
    let mut rate = vec![0u64; BUCKETS];
    for l in b.lines.iter().filter(talk) {
        let age = (now - l.time) / BUCKET;
        if (0..BUCKETS as i64).contains(&age) {
            rate[BUCKETS - 1 - age as usize] += 1;
        }
    }
    Stats {
        msgs: hour.len(),
        active: active.len(),
        links: b.lines.iter().map(|l| l.urls.len()).sum(),
        rate,
    }
}

fn draw_stats(f: &mut Frame, b: &Buffer, area: Rect) {
    let s = stats(b, Local::now().timestamp());
    let tiles = [
        ("nicks", b.nicks.len(), t().accent),
        ("msgs 1h", s.msgs, t().success),
        ("active 1h", s.active, t().warning),
        ("links", s.links, t().accent2),
    ];
    let areas = Layout::horizontal([
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Fill(1),
    ])
    .spacing(1)
    .split(area);
    for (i, (name, value, color)) in tiles.into_iter().enumerate() {
        let p = Paragraph::new(Span::styled(
            value.to_string(),
            Style::new().fg(color).bold(),
        ))
        .block(panel(title(name)));
        f.render_widget(p, areas[i]);
    }
    let block = panel(title("messages / 5m, last 3h"));
    let inner = block.inner(areas[4]);
    f.render_widget(block, areas[4]);
    let width = inner.width as usize;
    let data: Vec<u64> = s.rate[s.rate.len().saturating_sub(width)..].to_vec();
    f.render_widget(
        Sparkline::default()
            .data(data)
            .style(Style::new().fg(t().success)),
        inner,
    );
}

fn draw_side_stats(f: &mut Frame, b: &Buffer, area: Rect) {
    let s = stats(b, Local::now().timestamp());
    let block = panel(ititle(crate::icons::stats(), "stats"));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let cell = |value: usize, name: &str, color: Color| {
        let v = value.to_string();
        let pad = 12usize.saturating_sub(v.len() + 1 + name.len());
        vec![
            Span::styled(v, Style::new().fg(color).bold()),
            Span::styled(format!(" {name}"), Style::new().fg(t().dim)),
            Span::raw(" ".repeat(pad)),
        ]
    };
    let rows = vec![
        Line::from(
            [
                cell(b.nicks.len(), "nicks", t().accent),
                cell(s.msgs, "msgs 1h", t().success),
            ]
            .concat(),
        ),
        Line::from(
            [
                cell(s.active, "active 1h", t().warning),
                cell(s.links, "links", t().accent2),
            ]
            .concat(),
        ),
    ];
    let [numbers, spark] =
        Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(inner);
    f.render_widget(Paragraph::new(rows), numbers);
    let width = spark.width as usize;
    f.render_widget(
        Sparkline::default()
            .data(s.rate[s.rate.len().saturating_sub(width)..].to_vec())
            .style(Style::new().fg(t().success)),
        spark,
    );
}

// The images of the buffer, newest first, and only those of nick when it is set: the URL, the
// nick and the time.
fn image_items(app: &App, nick: Option<&str>) -> Vec<(String, String, i64)> {
    let mut items: Vec<(String, String, i64)> = Vec::new();
    let Some(b) = app.buffer() else {
        return items;
    };
    for l in b.lines.iter().rev() {
        if nick.is_some_and(|n| !l.nick.as_deref().is_some_and(|m| m.eq_ignore_ascii_case(n))) {
            continue;
        }
        for r in l.urls.iter().rev() {
            let url = &l.message[r.clone()];
            if matches!(app.previews.get(url), Some(Preview::Image(_)))
                && !items.iter().any(|(u, _, _)| u == url)
            {
                items.push((url.to_string(), l.nick.clone().unwrap_or_default(), l.time));
            }
        }
    }
    items
}

fn draw_gallery(f: &mut Frame, app: &mut App, area: Rect) {
    draw_images(f, app, area, None, "images");
}

// The wheel over a panel scrolls it. Returns how many items it skips, at most len - 1.
fn scroll_of(app: &mut App, key: &str, area: Rect, len: usize) -> usize {
    app.scroll_rects.push((area, key.to_string()));
    let skip = app
        .panel_scroll
        .get(key)
        .copied()
        .unwrap_or(0)
        .min(len.saturating_sub(1));
    app.panel_scroll.insert(key.to_string(), skip);
    skip
}

fn skipped(skip: usize) -> Span<'static> {
    if skip > 0 {
        Span::styled(format!("↑{skip} "), Style::new().fg(t().warning))
    } else {
        Span::raw("")
    }
}

// The images packed side by side, each with the cells of its small copy and a caption row. The
// small copy has its own protocol, so the grid never resizes the image of the chat.
fn draw_images(f: &mut Frame, app: &mut App, area: Rect, nick: Option<&str>, key: &str) {
    let items = image_items(app, nick);
    let skip = scroll_of(app, key, area, items.len());
    let block = panel(Line::from(vec![
        ititle(
            crate::icons::image(),
            if key == "gallery" {
                "gallery"
            } else {
                "images"
            },
        ),
        Span::styled(format!("{} ", items.len()), Style::new().fg(t().dim)),
        skipped(skip),
    ]));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if items.is_empty() {
        let p = Paragraph::new(Span::styled(
            "no images yet",
            Style::new().fg(t().dim).italic(),
        ));
        f.render_widget(p, inner);
        return;
    }
    // Square tiles that touch; each tile has a thin gap in its own pixels. The images panel
    // sets the width of a tile from [ui] grid_cols, the gallery and the profile use it too.
    let w = if key == "images" {
        let n = app.ui.grid_cols.max(1);
        app.tile_cols = (inner.width / n).max(2);
        app.tile_cols
    } else {
        app.tile_cols.min(inner.width).max(2)
    };
    let per_row = (inner.width / w).max(1);
    let left = inner.x + inner.width.saturating_sub(per_row * w) / 2;
    let urls: Vec<String> = items.into_iter().skip(skip).map(|(u, _, _)| u).collect();
    app.tiles(&urls[..urls.len().min(1)], w);
    let fit = {
        let h = app
            .previews
            .get(urls.first().map_or("", String::as_str))
            .and_then(Preview::thumb)
            .and_then(|t| t.mini.as_ref())
            .map_or(w as usize / 2, |m| m.rows) as u16;
        (inner.height / h.max(1) + 1) as usize * per_row as usize
    };
    let urls: Vec<String> = urls.into_iter().take(fit).collect();
    app.tiles(&urls, w);
    let (mut i, mut y) = (0u16, inner.y);
    for url in urls {
        let Some(m) = app
            .previews
            .get_mut(&url)
            .and_then(Preview::thumb_mut)
            .and_then(|t| t.mini.as_mut())
        else {
            continue;
        };
        let h = m.rows as u16;
        if i == per_row {
            i = 0;
            y += h;
        }
        if y + h > inner.bottom() {
            break;
        }
        let slot = Rect {
            x: left + i * w,
            y,
            width: w,
            height: h,
        };
        f.render_stateful_widget(StatefulImage::default(), slot, &mut m.proto);
        DRAWN.with_borrow_mut(|d| d.push(slot));
        app.hits.push((slot, Target::Url(url.clone())));
        app.spots.push((slot.x, slot.y, Target::Url(url)));
        i += 1;
    }
}

// Sections as in Slack: channels, direct messages, then the server and core buffers. Returns
// the area and the full name of each row, for clicks.
fn draw_buffers(f: &mut Frame, app: &App, area: Rect) -> Vec<(Rect, String)> {
    let net = app
        .state
        .buffers
        .iter()
        .find(|b| b.kind == "server")
        .map_or("weechat", |b| b.name());
    let (dot, state) = match &app.conn {
        Conn::Up(_) => (t().success, "online"),
        Conn::Connecting => (t().warning, "connecting"),
        Conn::Down(_) => (t().error, "offline"),
    };
    let block = panel(Line::from(vec![
        title(net),
        Span::styled("● ", Style::new().fg(dot)),
        Span::styled(format!("{state} "), Style::new().fg(t().dim)),
    ]));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let width = inner.width as usize;
    let mut hits = Vec::new();
    let mut y = inner.y;
    type Pick = fn(&Buffer) -> bool;
    let sections: [(&str, Pick); 3] = [
        ("channels", |b| b.kind == "channel"),
        ("direct messages", |b| b.kind == "private"),
        ("servers", |b| b.kind != "channel" && b.kind != "private"),
    ];
    for (name, pick) in sections {
        let list: Vec<&Buffer> = app.shown().filter(|b| pick(b)).collect();
        if list.is_empty() || y + 1 >= inner.bottom() {
            continue;
        }
        if y > inner.y {
            y += 1;
        }
        let head = Line::from(vec![
            Span::styled("▾ ", Style::new().fg(t().dim)),
            Span::styled(name, Style::new().fg(t().soft).bold()),
        ]);
        f.render_widget(
            head,
            Rect {
                y,
                height: 1,
                ..inner
            },
        );
        y += 1;
        for b in list {
            if y >= inner.bottom() {
                break;
            }
            let on = Some(b.full_name.as_str()) == app.current.as_deref();
            let badge = if b.highlights > 0 {
                chip(b.highlights.to_string(), t().bg, t().warning)
            } else if b.unread > 0 {
                chip(b.unread.to_string(), t().fg, t().overlay)
            } else {
                Span::raw("")
            };
            let style = if on {
                Style::new().fg(t().bright).bold()
            } else if b.highlights > 0 || b.unread > 0 {
                Style::new().fg(t().fg).bold()
            } else {
                Style::new().fg(t().soft)
            };
            let (glyph, name) = match b.kind.as_str() {
                "channel" => (
                    Span::styled(
                        format!(" {} ", crate::icons::channel()),
                        Style::new().fg(t().dim),
                    ),
                    b.name().trim_start_matches(['#', '&']),
                ),
                "private" => (
                    Span::styled(
                        format!(" {} ", crate::icons::nick(&t().name)),
                        Style::new().fg(nick_color(b.name())),
                    ),
                    b.name(),
                ),
                _ => (
                    Span::styled(
                        format!(" {} ", crate::icons::server()),
                        Style::new().fg(t().dim),
                    ),
                    b.name(),
                ),
            };
            let room = width.saturating_sub(5 + badge.width());
            let shown = fit_left(name, room);
            let pad = room.saturating_sub(shown.width());
            let mark = if on {
                Span::styled("▌", Style::new().fg(t().accent))
            } else {
                Span::raw(" ")
            };
            let line = Line::from(vec![
                mark,
                glyph,
                Span::raw(" "),
                Span::styled(shown, style),
                Span::raw(" ".repeat(pad)),
                badge,
            ]);
            let line = if on {
                line.style(Style::new().bg(t().overlay))
            } else {
                line
            };
            let r = Rect {
                y,
                height: 1,
                ..inner
            };
            f.render_widget(line, r);
            hits.push((r, b.full_name.clone()));
            y += 1;
        }
    }
    hits
}

fn draw_chat(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(b) = app.buffer() else {
        let hint = if !app.state.buffers.is_empty() && app.shown().next().is_none() {
            "All buffers are hidden. Press F1 to show them."
        } else {
            ""
        };
        let p = Paragraph::new(Span::styled(hint, Style::new().fg(t().warning)));
        f.render_widget(p.block(panel(title("chat"))), area);
        return;
    };
    // The chat is a box with the name of the buffer and its numbers, also in minimal mode.
    let glyph = if b.kind == "private" { "@" } else { "" };
    let block = panel(Line::from(vec![
        Span::styled(
            format!(" {glyph}{} ", b.name()),
            Style::new().fg(t().bright).bold(),
        ),
        Span::styled(
            format!("{} members · {} lines ", b.nicks.len(), b.lines.len()),
            Style::new().fg(t().dim),
        ),
    ]));
    let inner = block.inner(area);
    let playing = app
        .player
        .as_ref()
        .filter(|_| !app.video_full)
        .map(|p| (p.url.clone(), p.paused));
    let flash = app
        .flash
        .as_ref()
        .filter(|(_, _, at)| at.elapsed().as_secs() < 4)
        .map(|(t, m, _)| (*t, m.as_str()));
    let chat = chat_rows(
        b,
        inner.width as usize,
        inner.height as usize,
        app.scroll,
        &app.ui,
        &app.previews,
        ChatOpts {
            playing: playing.as_ref().map(|(u, p)| (u.as_str(), *p)),
            marker: app.marker,
            jump: app.jump.as_ref().map(|(t, m)| (*t, m.as_str())),
            flash,
            pulse: app.pulse(),
            shine: app.pulsing(),
        },
    );
    let len = b.lines.len().max(1);
    // A click on the name of the buffer in the title opens the switcher.
    let title_w = (b.name().width() + 3) as u16;
    app.mention_shown = chat.mention;
    app.hits.push((
        Rect {
            x: area.x + 1,
            width: title_w.min(area.width.saturating_sub(2)),
            height: 1,
            ..area
        },
        Target::Switcher,
    ));
    app.jump = None;
    if std::mem::take(&mut app.fx_new_line) && chat.scroll == 0 && app.ui.effects {
        let n = (chat.newest as u16).min(inner.height);
        let r = Rect {
            y: inner.bottom() - n,
            height: n,
            ..inner
        };
        app.fx
            .add_effect(fx::fade_from_fg(t().bg, (600, Interpolation::QuadOut)).with_area(r));
    }
    f.render_widget(Paragraph::new(chat.rows).block(block), area);
    // A scrollbar on the right edge, only while the chat is scrolled back.
    if chat.scroll > 0 {
        let mut state = ScrollbarState::new(len)
            .viewport_content_length(inner.height as usize)
            .position(len.saturating_sub(chat.below + 1));
        let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .thumb_symbol("┃")
            .track_style(Style::new().fg(t().line))
            .thumb_style(Style::new().fg(t().accent));
        let r = Rect {
            y: area.y + 1,
            height: area.height.saturating_sub(2),
            ..area
        };
        f.render_stateful_widget(bar, r, &mut state);
    }
    let x = (lead_w(&app.ui) + 2) as u16;
    for (row, url, rows, cols, small, cut) in chat.slots {
        let widget = match cut {
            Some(clip_top) => StatefulImage::default().resize(Resize::Crop(Some(CropOptions {
                clip_top,
                clip_left: false,
            }))),
            None => StatefulImage::default(),
        };
        let slot = Rect {
            x: inner.x + x,
            y: inner.y + row as u16,
            width: inner.width.saturating_sub(x).min(cols),
            height: rows as u16,
        };
        let frame = app
            .player
            .as_mut()
            .filter(|p| p.url == url && !app.video_full)
            .and_then(|p| p.frame.as_mut());
        let thumb = app.previews.get_mut(&url).and_then(Preview::thumb_mut);
        if let Some(frame) = frame {
            f.render_stateful_widget(widget, slot, frame);
            DRAWN.with_borrow_mut(|d| d.push(slot));
        } else if let Some(th) = thumb {
            let proto = match th.mini.as_mut() {
                Some(m) if small => &mut m.proto,
                _ => &mut th.proto,
            };
            f.render_stateful_widget(widget, slot, proto);
            DRAWN.with_borrow_mut(|d| d.push(slot));
        }
        app.hits.push((slot, Target::Url(url.clone())));
        // The label goes on the bar before the image, so it does not cover the image.
        app.spots.push((slot.x - 2, slot.y, Target::Url(url)));
    }
    for (row, col, w, text) in chat.reacts {
        let r = Rect {
            x: inner.x + col as u16,
            y: inner.y + row as u16,
            width: w as u16,
            height: 1,
        };
        app.hits.push((r.intersection(inner), Target::Insert(text)));
    }
    for (row, l) in chat.links {
        let col = l.col.min(inner.width as usize) as u16;
        let r = Rect {
            x: inner.x + col,
            y: inner.y + row as u16,
            width: (l.width as u16).min(inner.width - col),
            height: 1,
        };
        if l.start {
            app.spots.push((r.x, r.y, Target::Url(l.url.clone())));
        }
        app.hits.push((r, Target::Url(l.url)));
    }
    for (row, col, w, nick) in chat.nicks {
        let col = (col as u16).min(inner.width);
        let r = Rect {
            x: inner.x + col,
            y: inner.y + row as u16,
            width: (w as u16).min(inner.width - col),
            height: 1,
        };
        app.nick_hits.push((r, nick));
    }
    app.jump_rect = None;
    if chat.scroll > 0 {
        let label = format!("↓ newest · {} rows up", chat.scroll);
        let w = label.width() as u16 + 2;
        let r = Rect {
            x: inner.right().saturating_sub(w),
            y: inner.bottom().saturating_sub(1),
            width: w.min(inner.width),
            height: 1,
        };
        f.render_widget(Line::from(chip(label, t().bg, t().accent2)), r);
        app.jump_rect = Some(r);
    }
    app.scroll = chat.scroll;
    app.chat_height = inner.height as usize;
    app.chat_rect = inner;
    // The edge after the nick column can be dragged, in the classic and rail styles.
    if app.ui.style != MsgStyle::Slack && inner.width > 0 {
        let x = inner.x + lead_w(&app.ui) as u16 - 1;
        let edge = Rect {
            x,
            width: 1,
            ..inner
        };
        if app.drag == Some(Drag::Gutter) && x < inner.right() {
            let buf = f.buffer_mut();
            for y in edge.top()..edge.bottom() {
                buf[(x, y)].set_symbol("┊").set_fg(t().accent);
            }
        }
        app.edges.push((edge, Drag::Gutter));
    }
    app.visible_urls = chat.urls;
}

pub struct Chat {
    pub rows: Vec<Line<'static>>,
    // A mention is on the screen.
    pub mention: bool,
    pub scroll: usize,
    // The first screen row, the URL and the cells of each image slot that is fully on the
    // screen.
    // Row, url, rows, cols, small copy, and Some(clip the top) when only a part shows.
    pub slots: Vec<(usize, String, usize, u16, bool, Option<bool>)>,
    // The URLs of the lines that are on the screen.
    pub urls: Vec<String>,
    // The screen row and the cells of each part of a link.
    pub links: Vec<(usize, Link)>,
    // The screen row, the column, the width and the name of each nick cell.
    pub nicks: Vec<(usize, usize, usize, String)>,
    // The lines of the buffer below the screen, for the scrollbar.
    pub below: usize,
    // The screen row, the column, the width and the input text of each reaction chip.
    pub reacts: Vec<(usize, usize, usize, String)>,
    // The rows of the newest line, at the bottom.
    pub newest: usize,
}

// The part of a link on one row. start is true when the part has the start of the URL.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub col: usize,
    pub width: usize,
    pub url: String,
    pub start: bool,
}

#[derive(Clone, Default)]
struct Row {
    line: Line<'static>,
    // The URL, the rows and columns of an image slot that starts on this row, and true when
    // it shows the small copy.
    image: Option<(String, usize, u16, bool)>,
    links: Vec<Link>,
    nick: Option<(usize, usize, String)>,
    // The column, the width and the text for the input of each reaction chip.
    reacts: Vec<(usize, usize, String)>,
}

impl Row {
    fn new(line: Line<'static>) -> Self {
        Self {
            line,
            ..Self::default()
        }
    }
}

// The cells before the text of a message, where the previews line up.
fn lead_w(ui: &UiConfig) -> usize {
    let n = nick_w(ui);
    match ui.style {
        MsgStyle::Slack => AVATAR_W,
        MsgStyle::Rail => n,
        MsgStyle::Classic if ui.timestamps => 6 + n + 1,
        MsgStyle::Classic => n + 1,
    }
}

// The cells of the nick column of the classic and rail styles ([ui] nick_width).
// The width with the sidebar on screen, or the full width without it.
fn nick_w(ui: &UiConfig) -> usize {
    let w = if SIDE.get() {
        ui.nick_width
    } else {
        ui.nick_width_full
    };
    (w as usize).clamp(3, 20)
}

#[derive(Default, Clone, Copy)]
pub struct ChatOpts<'a> {
    // The URL of the video that plays in its slot, and true when it is paused.
    pub playing: Option<(&'a str, bool)>,
    // The time of the last line that was read: a "new messages" rule goes above the lines after it.
    pub marker: Option<i64>,
    // A line, by its time and text, to put in the middle of the chat.
    pub jump: Option<(i64, &'a str)>,
    // A line to light up, a hit of the search.
    pub flash: Option<(i64, &'a str)>,
    // From 0 to 1 and back: the glow of the mention bubbles.
    pub pulse: f32,
    // The 6 s after a new mention: a shine sweeps over its text.
    pub shine: bool,
}

pub fn chat_rows(
    b: &Buffer,
    width: usize,
    height: usize,
    scroll: usize,
    ui: &UiConfig,
    previews: &Cache,
    opts: ChatOpts,
) -> Chat {
    let ChatOpts {
        playing,
        marker,
        jump,
        flash,
        pulse,
        shine,
    } = opts;
    GLOW.set(pulse);
    let is = |l: &model::Line, t: Option<(i64, &str)>| {
        t.is_some_and(|(time, msg)| l.time == time && l.message == msg)
    };
    // The rows of the jump target, from the bottom, once the loop has passed it.
    let mut target: Option<(usize, usize)> = None;
    let enough = |n: usize, target: Option<(usize, usize)>| match (jump, target) {
        (Some(_), None) => false,
        (_, Some((s, e))) => n > (s + e) / 2 + height / 2,
        _ => n >= height + scroll,
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut spans: Vec<(usize, usize, &model::Line)> = Vec::new();
    let addr = |l: &model::Line| l as *const model::Line as usize;
    let (reacts, hidden) = crate::react::reactions(&b.lines);
    let hidden: HashSet<usize> = hidden.into_iter().map(|i| addr(&b.lines[i])).collect();
    let reacts: HashMap<usize, Vec<crate::react::Reaction>> = reacts
        .into_iter()
        .map(|(i, r)| (addr(&b.lines[i]), r))
        .collect();
    let mut iter = b
        .lines
        .iter()
        .rev()
        .filter(|l| ui.joins_parts || l.kind != Kind::Event)
        .filter(|l| !hidden.contains(&addr(l)))
        .peekable();
    let lead_n = lead_w(ui);
    let lead = || match ui.style {
        MsgStyle::Rail => vec![
            Span::raw(" ".repeat(nick_w(ui) - 1)),
            Span::styled(RAIL, Style::new().fg(t().line)),
        ],
        _ => vec![Span::raw(" ".repeat(lead_n))],
    };
    let time_cols = if ui.style == MsgStyle::Rail {
        time_w(ui.timestamps)
    } else {
        0
    };
    let w = width.saturating_sub(lead_n + time_cols);
    // Lines that a run of events gave back, because the run was too short to fold.
    let mut pending: std::collections::VecDeque<&model::Line> = Default::default();
    while let Some(l) = pending.pop_front().or_else(|| iter.next()) {
        let start = rows.len();
        if l.kind == Kind::Event && pending.is_empty() {
            let mut run = vec![l];
            while let Some(o) = iter.peek()
                && o.kind == Kind::Event
                && day(o.time) == day(l.time)
            {
                run.push(iter.next().unwrap());
            }
            if run.len() >= 3 {
                rows.push(fold_row(&run, &lead));
                let older = iter.peek().copied();
                spans.push((start, rows.len(), l));
                if let Some(m) = marker
                    && l.time > m
                    && older.is_none_or(|o| o.time <= m)
                {
                    rows.push(new_rule(width));
                }
                if let Some(o) = older
                    && day(o.time) != day(l.time)
                {
                    rows.push(day_rule(b, l.time, width));
                }
                if enough(rows.len(), target) {
                    break;
                }
                continue;
            }
            pending.extend(run.into_iter().skip(1));
        }
        let older = pending.front().copied().or_else(|| iter.peek().copied());
        let shown = if ui.hide_image_urls {
            without_images(l, previews)
        } else {
            None
        };
        let v = shown.as_ref().unwrap_or(l);
        // A mention drops your nick at its start: "tugg: hi" shows "hi".
        let short = if v.highlight {
            without_me(v, &b.me)
        } else {
            None
        };
        let v = short.as_ref().unwrap_or(v);
        let body = match ui.style {
            MsgStyle::Slack => slack_rows(v, older, width, ui.timestamps, pulse, shine),
            MsgStyle::Rail => rail_rows(v, older, width, ui.timestamps, nick_w(ui) - 1),
            MsgStyle::Classic => line_rows(v, older, width, ui.timestamps, nick_w(ui)),
        };
        let body = if is(l, flash) {
            body.into_iter()
                .map(|mut r| {
                    r.line = std::mem::take(&mut r.line).style(Style::new().bg(t().mention));
                    r
                })
                .collect()
        } else {
            body
        };
        let extra = preview_rows(l, &lead, w, previews, playing);
        if let Some(chips) = reacts.get(&addr(l)) {
            rows.push(react_row(chips, &nick_of(l), &lead));
        }
        rows.extend(extra.into_iter().rev());
        rows.extend(body.into_iter().rev());
        spans.push((start, rows.len(), l));
        if is(l, jump) {
            target = Some((start, rows.len()));
        }
        // A little air: an empty row under a day rule and where the speaker changes.
        let speaker = |x: &model::Line| {
            matches!(x.kind, Kind::Msg | Kind::Action)
                .then(|| x.nick.as_deref().map(str::to_lowercase))
                .flatten()
        };
        let turn = |o: &model::Line| {
            speaker(o).is_some() && speaker(l).is_some() && speaker(o) != speaker(l)
        };
        if let Some(o) = older
            && (day(o.time) != day(l.time)
                || match ui.air {
                    Air::Off => false,
                    Air::Pause => turn(o) && l.time - o.time >= 180,
                    Air::Speaker => turn(o),
                })
        {
            rows.push(Row::default());
        }
        if let Some(m) = marker
            && l.time > m
            && older.is_none_or(|o| o.time <= m)
        {
            rows.push(new_rule(width));
        }
        if let Some(o) = older
            && day(o.time) != day(l.time)
        {
            rows.push(day_rule(b, l.time, width));
        }
        if enough(rows.len(), target) {
            break;
        }
    }
    let scroll = match target {
        Some((s, e)) => ((s + e) / 2).saturating_sub(height / 2),
        None => scroll,
    };
    let scroll = scroll.min(rows.len().saturating_sub(height));
    // An image at the top or the bottom edge shows its visible part. rows is from the bottom:
    // the first row of a slot is rows[j], its last row rows[j - n + 1].
    let shown = rows.len().saturating_sub(scroll).min(height);
    let mut slots = Vec::new();
    if shown > 0 {
        let top = scroll + shown - 1;
        for (j, r) in rows.iter().enumerate() {
            let Some((url, n, cols, small)) = r.image.clone() else {
                continue;
            };
            let low = (j + 1).saturating_sub(n);
            let (a, b) = (j.min(top), low.max(scroll));
            if a < b || j < scroll {
                continue;
            }
            let cut = if j > top {
                Some(true)
            } else if low < scroll {
                Some(false)
            } else {
                None
            };
            slots.push((height - shown + top - a, url, a - b + 1, cols, small, cut));
        }
        slots.sort_by_key(|s| s.0);
    }
    let below = spans.iter().filter(|&&(_, end, _)| end <= scroll).count();
    let mention = spans
        .iter()
        .any(|&(start, end, l)| l.highlight && start < scroll + height && end > scroll);
    let newest = spans.first().map_or(0, |&(s, e, _)| e - s);
    let urls = spans
        .into_iter()
        .filter(|&(start, end, _)| start < scroll + height && end > scroll)
        .flat_map(|(_, _, l)| l.urls.iter().map(|r| l.message[r.clone()].to_string()))
        .collect();
    let mut out: Vec<Row> = rows.into_iter().skip(scroll).take(height).collect();
    out.reverse();
    let mut pad = vec![Row::default(); height.saturating_sub(out.len())];
    pad.append(&mut out);
    let mut lines = Vec::new();
    let mut reacts = Vec::new();
    let mut links = Vec::new();
    let mut nicks = Vec::new();
    for (i, row) in pad.into_iter().enumerate() {
        if let Some((col, w, nick)) = row.nick {
            nicks.push((i, col, w, nick));
        }
        reacts.extend(row.reacts.into_iter().map(|(c, w, s)| (i, c, w, s)));
        links.extend(row.links.into_iter().map(|l| (i, l)));
        lines.push(row.line);
    }
    Chat {
        mention,
        rows: lines,
        scroll,
        slots,
        urls,
        links,
        nicks,
        below,
        newest,
        reacts,
    }
}

// A run of joins, parts and other events in one dim row, as the folded lines of tjatt.
fn fold_row(run: &[&model::Line], lead: &dyn Fn() -> Vec<Span<'static>>) -> Row {
    let (mut joined, mut left, mut other) = (0, 0, 0);
    let mut names: Vec<&str> = Vec::new();
    // The run is newest first. The names go in the order of time.
    for l in run.iter().rev() {
        match l.prefix.trim() {
            "-->" => joined += 1,
            "<--" => left += 1,
            _ => other += 1,
        }
        if let Some(n) = l.message.split_whitespace().next()
            && !names.contains(&n)
        {
            names.push(n);
        }
    }
    let mut parts = Vec::new();
    if joined > 0 {
        parts.push(format!("{joined} joined"));
    }
    if left > 0 {
        parts.push(format!("{left} left"));
    }
    if other > 0 {
        parts.push(format!("{other} more"));
    }
    let mut who = names.iter().take(4).copied().collect::<Vec<_>>().join(", ");
    if names.len() > 4 {
        who.push_str(&format!(" +{}", names.len() - 4));
    }
    let mut spans = lead();
    spans.push(Span::styled("⇄ ", Style::new().fg(t().accent2)));
    spans.push(Span::styled(
        format!("{}: {who}", parts.join(", ")),
        Style::new().fg(t().dim).italic(),
    ));
    Row::new(Line::from(spans))
}

// The reactions of a line as chips: the emoji and the count, in the accent when one is yours. A
// click puts the same reaction in the input.
fn react_row(
    chips: &[crate::react::Reaction],
    parent: &str,
    lead: &dyn Fn() -> Vec<Span<'static>>,
) -> Row {
    let mut spans = lead();
    let mut col: usize = spans.iter().map(|s| s.width()).sum();
    let mut hits = Vec::new();
    for r in chips {
        let bg = if r.mine {
            theme::mix(t().accent, t().bg, 0.3)
        } else {
            t().overlay
        };
        let c = chip(format!("{} {}", r.emoji, r.nicks.len()), t().bright, bg);
        let w = c.width();
        hits.push((col, w, format!("{parent}: {}", r.emoji)));
        spans.push(c);
        spans.push(Span::raw(" "));
        col += w + 1;
    }
    Row {
        reacts: hits,
        ..Row::new(Line::from(spans))
    }
}

// The rule above the first line that came after the last visit, as in Slack.
fn new_rule(width: usize) -> Row {
    let label = " new messages ";
    let left = width.saturating_sub(label.width() + 2);
    Row::new(Line::from(vec![
        Span::styled("─".repeat(left), Style::new().fg(t().error)),
        Span::styled(label, Style::new().fg(t().error).bold()),
        Span::styled("──", Style::new().fg(t().error)),
    ]))
}

// The line without "<me>:" at its start, or None when it has no such start.
fn without_me(l: &model::Line, me: &str) -> Option<model::Line> {
    let rest = model::strip_me(&l.message, me);
    if rest.len() == l.message.len() {
        return None;
    }
    let cut = l.message.len() - rest.len();
    Some(model::Line {
        message: rest.to_string(),
        urls: crate::proto::find_urls(rest),
        paint: l
            .paint
            .iter()
            .filter(|(r, _)| r.start >= cut)
            .map(|(r, p)| (r.start - cut..r.end - cut, *p))
            .collect(),
        ..l.clone()
    })
}

// The line without the links that have an image preview, or None when it has none.
fn without_images(l: &model::Line, previews: &Cache) -> Option<model::Line> {
    let hide: Vec<&Range<usize>> = l
        .urls
        .iter()
        .filter(|r| {
            matches!(
                previews.get(&l.message[(*r).clone()]),
                Some(Preview::Image(_))
            )
        })
        .collect();
    if hide.is_empty() {
        return None;
    }
    let mut msg = String::new();
    let mut at = 0;
    for r in hide {
        msg.push_str(&l.message[at..r.start]);
        at = r.end;
    }
    msg.push_str(&l.message[at..]);
    let message = msg.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(model::Line {
        urls: crate::proto::find_urls(&message),
        message,
        paint: Vec::new(),
        ..l.clone()
    })
}

// The spans of the line start with a prefix. The links get the width of the prefix.
fn text_row(mut spans: Vec<Span<'static>>, text: (Vec<Span<'static>>, Vec<Link>)) -> Row {
    let col: usize = spans.iter().map(|s| s.width()).sum();
    spans.extend(text.0);
    Row {
        line: Line::from(spans),
        image: None,
        nick: None,
        reacts: Vec::new(),
        links: text
            .1
            .into_iter()
            .map(|l| Link {
                col: l.col + col,
                ..l
            })
            .collect(),
    }
}

// The card and image rows under a line, as a compact Slack unfurl: the small copy of the image
// at the left, then the site and the facts, the title and one more row. A video file has its
// poster and player under the card. lead is the gutter before them. An image slot is marked on
// its first row, two cells after the lead.
fn preview_rows(
    l: &model::Line,
    lead: &dyn Fn() -> Vec<Span<'static>>,
    w: usize,
    previews: &Cache,
    playing: Option<(&str, bool)>,
) -> Vec<Row> {
    let cw = w.clamp(8, 84);
    // The bar of a card has the color of the nick that posted it.
    let edge = l.nick.as_deref().map_or(t().accent2, nick_color);
    let row = |mut spans: Vec<Span<'static>>, tint: bool| {
        let mut v = lead();
        if tint {
            let used: usize = spans.iter().map(|s| s.width()).sum();
            spans.push(Span::raw(" ".repeat(cw.saturating_sub(used + 2))));
            v.push(Span::styled("▎ ", Style::new().fg(edge).bg(t().card)));
            v.extend(spans.into_iter().map(|s| {
                let style = s.style.bg(t().card);
                s.style(style)
            }));
        } else {
            v.push(Span::styled("▎ ", Style::new().fg(edge)));
            v.extend(spans);
        }
        Row::new(Line::from(v))
    };
    let slot = |url: &str, rows: usize, cols: u16| {
        let mut out = vec![Row {
            image: Some((url.to_string(), rows, cols, false)),
            ..row(vec![], false)
        }];
        out.extend((1..rows).map(|_| row(vec![], false)));
        out
    };
    let mut out = Vec::new();
    for r in &l.urls {
        let url = &l.message[r.clone()];
        match previews.get(url) {
            Some(Preview::Card(cv)) => {
                let c = &cv.card;
                let small = cv
                    .thumb
                    .as_ref()
                    .and_then(|t| t.mini.as_ref())
                    .filter(|_| cv.rows == 0);
                let gap = small.map_or(0, |m| m.cols as usize + 1);
                let room = cw.saturating_sub(3 + gap);
                let mut text: Vec<Vec<Span<'static>>> = Vec::new();
                let site = fit_left(&c.site, (room / 2).saturating_sub(2));
                let meta = card_meta(c);
                let mut head = vec![
                    Span::styled(
                        format!("{} ", crate::icons::site(url, c.video)),
                        Style::new().fg(t().accent),
                    ),
                    Span::styled(site.clone(), Style::new().fg(t().accent2).bold()),
                ];
                if !meta.is_empty() {
                    head.push(Span::styled(
                        fit_left(
                            &format!("  {}", meta.join(" · ")),
                            room.saturating_sub(site.width()),
                        ),
                        Style::new().fg(t().dim),
                    ));
                }
                text.push(head);
                text.push(vec![Span::styled(
                    fit_left(&c.title, room),
                    Style::new().fg(t().bright).bold(),
                )]);
                if c.video {
                    let state = match playing {
                        Some((u, true)) if u == url => "❚❚ paused · M-p play · M-v full · Esc stop",
                        Some((u, false)) if u == url => {
                            "▶ playing · M-p pause · M-v full · Esc stop"
                        }
                        _ if preview::is_video_site(url) => "▶ open in mpv",
                        _ => "▶ play here · M-v full screen",
                    };
                    text.push(vec![Span::styled(
                        fit_left(state, room),
                        Style::new().fg(t().accent).bold(),
                    )]);
                } else if !c.text.is_empty() {
                    text.push(vec![Span::styled(
                        fit_left(&c.text, room),
                        Style::new().fg(t().soft),
                    )]);
                }
                let n = text.len().max(small.map_or(0, |m| m.rows));
                let mut text = text.into_iter();
                for i in 0..n {
                    let mut spans = vec![Span::raw(" ".repeat(gap))];
                    spans.extend(text.next().unwrap_or_default());
                    let mut r = row(spans, true);
                    if i == 0
                        && let Some(m) = small
                    {
                        r.image = Some((url.to_string(), m.rows, m.cols, true));
                    }
                    out.push(r);
                }
                if cv.rows > 0 {
                    let cols = cv.thumb.as_ref().map_or(VIDEO_COLS, |t| t.cols);
                    out.extend(slot(url, cv.rows, cols));
                }
            }
            Some(Preview::Image(th)) => out.extend(slot(url, th.rows, th.cols)),
            _ => {}
        }
    }
    out
}

fn clock(time: i64) -> String {
    Local
        .timestamp_opt(time, 0)
        .single()
        .map_or_else(|| "--:--".to_string(), |t| t.format("%H:%M").to_string())
}

fn day(time: i64) -> Option<chrono::NaiveDate> {
    Local
        .timestamp_opt(time, 0)
        .single()
        .map(|t| t.date_naive())
}

// A rule with the date in the middle, between the lines of two days.
// It has the messages and people of the day, as a short daily update.
fn day_rule(b: &Buffer, time: i64, width: usize) -> Row {
    let date = Local
        .timestamp_opt(time, 0)
        .single()
        .map_or_else(String::new, |t| t.format("%A %-d %B").to_string());
    let d = day(time);
    let mut people: Vec<&str> = Vec::new();
    let mut msgs = 0;
    for l in b.lines.iter().filter(|l| day(l.time) == d) {
        if let (Kind::Msg | Kind::Action, Some(n)) = (l.kind, l.nick.as_deref()) {
            msgs += 1;
            if !people.contains(&n) {
                people.push(n);
            }
        }
    }
    let g = t().glyph;
    let label = format!(
        " {g} {date} · {msgs} messages · {} people {g} ",
        people.len()
    );
    let left = width.saturating_sub(label.width()) / 2;
    let right = width.saturating_sub(label.width() + left);
    Row::new(Line::from(vec![
        Span::styled("─".repeat(left), Style::new().fg(t().line)),
        Span::styled(label, Style::new().fg(t().accent2).bold()),
        Span::styled("─".repeat(right), Style::new().fg(t().line)),
    ]))
}

fn nick_of(l: &model::Line) -> String {
    l.nick.clone().unwrap_or_else(|| {
        l.prefix
            .trim_start_matches(['~', '&', '@', '%', '+'])
            .to_string()
    })
}

// The styles of the nick cell and of the text.
fn styles(l: &model::Line, color: Color) -> (Style, Style) {
    match l.kind {
        // A mention: the nick in the warning color and warm text, with no background.
        Kind::Msg if l.highlight => {
            let g = GLOW.get();
            (
                Style::new()
                    .fg(theme::mix(t().bright, t().warning, 0.6 * g))
                    .bold(),
                Style::new().fg(theme::mix(t().warning, t().bright, 0.35 + 0.3 * g)),
            )
        }
        Kind::Msg => (Style::new().fg(color).bold(), Style::new().fg(t().fg)),
        Kind::Action => (
            Style::new().fg(color).bold(),
            Style::new().fg(theme::mix(color, t().fg, 0.45)).italic(),
        ),
        Kind::Event => (
            Style::new().fg(event_icon(l).1).bold(),
            Style::new().fg(t().dim).italic(),
        ),
        Kind::Other => (Style::new().fg(t().soft), Style::new().fg(t().soft)),
    }
}

// WeeChat gives joins the prefix --> and parts and quits the prefix <--.
fn event_icon(l: &model::Line) -> (&'static str, Color) {
    match l.prefix.trim() {
        "-->" => ("→", t().success),
        "<--" => ("←", t().error),
        _ => ("•", t().dim),
    }
}

// The prefixes of WeeChat for server lines, like -- and ===, become a dot.
fn other_cell(prefix: &str) -> &str {
    if prefix
        .trim()
        .chars()
        .all(|c| matches!(c, '-' | '=' | '<' | '>' | '!'))
    {
        "•"
    } else {
        prefix
    }
}

// A row background only for /me lines. Own lines and mentions have none: a band behind the
// time, the nick and part of the text looked odd.
fn tint(l: &model::Line) -> Option<Color> {
    if l.own || l.highlight {
        None
    } else if l.kind == Kind::Action {
        Some(theme::mix(nick_color(&nick_of(l)), t().bg, 0.08))
    } else {
        None
    }
}

// The classic style. A narrow nick column (under 10) is kept calm: the nick only on the first
// line of a run, without its mode sign and cut with "…", and the time only when it changes.
fn line_rows(
    l: &model::Line,
    older: Option<&model::Line>,
    width: usize,
    timestamps: bool,
    nick_w: usize,
) -> Vec<Row> {
    let narrow = nick_w < 10;
    let (cell_style, text_style) = styles(l, nick_color(&nick_of(l)));
    let cont = narrow
        && l.kind == Kind::Msg
        && l.nick.is_some()
        && older.is_some_and(|o| {
            o.kind == Kind::Msg
                && o.nick == l.nick
                && l.time - o.time < 600
                && day(o.time) == day(l.time)
        });
    let same_time = narrow && older.is_some_and(|o| clock(o.time) == clock(l.time));
    let time = if same_time {
        " ".repeat(5)
    } else {
        clock(l.time)
    };
    let nick = nick_of(l);
    let cell = match l.kind {
        Kind::Action => "*",
        Kind::Event => event_icon(l).0,
        Kind::Other => other_cell(&l.prefix),
        _ if cont => "",
        _ if narrow => nick.as_str(),
        _ => l.prefix.as_str(),
    };
    let gutter = if timestamps {
        6 + nick_w + 1
    } else {
        nick_w + 1
    };
    let text_w = width.saturating_sub(gutter).max(10);
    let cell = if narrow && cell.width() > nick_w {
        format!("{}…", fit_left(cell, nick_w).trim_end_matches('+'))
    } else {
        fit_left(cell, nick_w)
    };
    let pad = nick_w - cell.width();
    let tint = tint(l);
    wrap(&l.message, text_w)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let spans = if i == 0 {
                let mut v = Vec::new();
                if timestamps {
                    v.push(Span::styled(format!("{time} "), Style::new().fg(t().dim)));
                }
                v.extend([
                    Span::raw(" ".repeat(pad)),
                    Span::styled(cell.clone(), cell_style),
                    Span::raw(" "),
                ]);
                v
            } else {
                vec![Span::raw(" ".repeat(gutter))]
            };
            let mut row = text_row(
                spans,
                styled_range(&l.message, r, &l.urls, &l.paint, text_style),
            );
            if i == 0 && !cell.is_empty() && matches!(l.kind, Kind::Msg | Kind::Action) {
                let col = if timestamps { 6 } else { 0 } + pad;
                row.nick = Some((col, cell.width(), nick_of(l)));
            }
            if let Some(bg) = tint {
                row.line = row.line.style(Style::new().bg(bg));
            }
            row
        })
        .collect()
}

// Minimal mode: the nick once per run, right aligned, a rail in its color, the time at the
// right edge when it changes.
fn rail_rows(
    l: &model::Line,
    older: Option<&model::Line>,
    width: usize,
    timestamps: bool,
    rail_w: usize,
) -> Vec<Row> {
    let nick = nick_of(l);
    let color = nick_color(&nick);
    let (cell_style, text_style) = styles(l, color);
    let talk = matches!(l.kind, Kind::Msg | Kind::Action);
    let cont = l.kind == Kind::Msg
        && !l.highlight
        && l.nick.is_some()
        && older
            .is_some_and(|o| o.kind == Kind::Msg && o.nick == l.nick && day(o.time) == day(l.time));
    let show_time = timestamps && (!cont || older.is_some_and(|o| clock(o.time) != clock(l.time)));
    let (cell, rail) = match l.kind {
        Kind::Event => (event_icon(l).0.to_string(), t().line),
        Kind::Msg | Kind::Action if l.highlight => (fit_left(&nick, rail_w - 1), t().warning),
        Kind::Msg | Kind::Action => (fit_left(&nick, rail_w - 1), color),
        Kind::Other => (fit_left(other_cell(&l.prefix), rail_w - 1), t().line),
    };
    let pad = rail_w - 1 - cell.width();
    let text_w = width
        .saturating_sub(rail_w + 1 + time_w(timestamps))
        .max(10);
    let tint = tint(l);
    wrap(&l.message, text_w)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let first = i == 0 && !cont;
            let spans = if first {
                vec![
                    Span::raw(" ".repeat(pad)),
                    Span::styled(cell.clone(), cell_style),
                    Span::raw(" "),
                    Span::styled(RAIL, Style::new().fg(rail)),
                ]
            } else {
                vec![
                    Span::raw(" ".repeat(rail_w)),
                    Span::styled(RAIL, Style::new().fg(theme::mix(rail, t().bg, 0.45))),
                ]
            };
            let mut row = text_row(
                spans,
                styled_range(&l.message, r, &l.urls, &l.paint, text_style),
            );
            if first && talk {
                row.nick = Some((pad, cell.width(), nick.clone()));
            }
            if i == 0 && show_time {
                let used = row.line.width();
                row.line
                    .push_span(Span::raw(" ".repeat(width.saturating_sub(used + 5))));
                row.line
                    .push_span(Span::styled(clock(l.time), Style::new().fg(t().dim)));
            }
            if let Some(bg) = tint {
                row.line = row.line.style(Style::new().bg(bg));
            }
            row
        })
        .collect()
}

// Slack: a header row with an avatar, the nick and the time once per run, then the text under
// it. Joins, parts and server lines take one dim row.
fn slack_rows(
    l: &model::Line,
    older: Option<&model::Line>,
    width: usize,
    timestamps: bool,
    pulse: f32,
    shine: bool,
) -> Vec<Row> {
    let nick = nick_of(l);
    let color = nick_color(&nick);
    let (_, text_style) = styles(l, color);
    let talk = matches!(l.kind, Kind::Msg | Kind::Action);
    // A run ends after 10 minutes, as the groups of tjatt.
    let cont = talk
        && !l.highlight
        && l.nick.is_some()
        && older.is_some_and(|o| {
            matches!(o.kind, Kind::Msg | Kind::Action)
                && o.nick == l.nick
                && !o.highlight
                && l.time - o.time < 600
                && day(o.time) == day(l.time)
        });
    let tint = tint(l);
    let text_w = width.saturating_sub(AVATAR_W).max(10);
    let mut out = Vec::new();
    if talk && !cont {
        let avatar = if l.highlight { t().warning } else { color };
        // The nick of a mention is a pill that pulses with the glow.
        let mut spans = if l.highlight {
            let (a, b) = caps();
            let glow = theme::mix(t().warning, t().bg, 0.3 + 0.5 * pulse);
            vec![
                Span::styled(
                    format!(" {} ", crate::icons::nick(&t().name)),
                    Style::new().fg(avatar),
                ),
                Span::styled(
                    format!("{a}{nick}{b}"),
                    Style::new()
                        .fg(theme::mix(t().bg, t().bright, pulse * 0.6))
                        .bg(glow)
                        .bold(),
                ),
            ]
        } else {
            let mut v = vec![Span::styled(
                format!(" {}  ", crate::icons::nick(&t().name)),
                Style::new().fg(avatar),
            )];
            v.extend(nick_spans(&nick, color));
            v
        };
        let nick_w: usize = spans.iter().skip(1).map(|s| s.width()).sum();
        if timestamps {
            spans.push(Span::styled(
                format!("  {}", clock(l.time)),
                Style::new().fg(t().dim),
            ));
        }
        let mut row = Row::new(Line::from(spans));
        row.nick = Some((0, 4 + nick_w, nick.clone()));
        out.push(row);
    }
    // Mentions and your own messages are speech bubbles. A mention glows while pulse moves.
    if talk && l.highlight && !l.message.is_empty() {
        out.extend(mention_rows(l, text_w, pulse, shine));
        return out;
    }
    if l.kind == Kind::Msg && l.own && !l.message.is_empty() {
        out.extend(bubble(l, text_w, theme::mix(t().accent, t().bg, 0.12)));
        return out;
    }
    let (lead, text_style) = match l.kind {
        Kind::Event => {
            let (icon, c) = event_icon(l);
            (
                vec![
                    Span::raw("  "),
                    Span::styled(format!("{icon} "), Style::new().fg(c)),
                ],
                text_style,
            )
        }
        Kind::Other => (
            vec![
                Span::raw("  "),
                Span::styled("• ", Style::new().fg(t().line)),
            ],
            text_style,
        ),
        Kind::Action => (
            vec![
                Span::raw("  "),
                Span::styled("* ", Style::new().fg(color).bold()),
            ],
            text_style,
        ),
        _ => (vec![Span::raw(" ".repeat(AVATAR_W))], text_style),
    };
    let text_rows = if talk && l.message.is_empty() {
        Vec::new()
    } else {
        wrap(&l.message, text_w)
    };
    for (i, r) in text_rows.into_iter().enumerate() {
        let first = i == 0;
        let mut row = text_row(
            if first || (talk && l.kind != Kind::Action) {
                lead.clone()
            } else {
                vec![Span::raw(" ".repeat(AVATAR_W))]
            },
            styled_range(&l.message, r, &l.urls, &l.paint, text_style),
        );
        if !talk && timestamps && first {
            let used = row.line.width();
            row.line
                .push_span(Span::raw(" ".repeat(width.saturating_sub(used + 5))));
            row.line
                .push_span(Span::styled(clock(l.time), Style::new().fg(t().line)));
        }
        out.push(row);
    }
    // Your own messages are bubbles in this style, so a header row of yours gets no band.
    if let Some(bg) = tint.filter(|_| !l.own) {
        for row in &mut out {
            row.line = std::mem::take(&mut row.line).style(Style::new().bg(bg));
        }
    }
    out
}

// A message that mentions you: no background, but a glowing bar at the left and warm text. While
// the glow runs (pulse > 0), a shine sweeps over the text, once every 1.4 s.
fn mention_rows(l: &model::Line, text_w: usize, pulse: f32, shine: bool) -> Vec<Row> {
    let bar = theme::mix(t().warning, t().bg, 0.55 + 0.45 * pulse);
    let warm = theme::mix(t().warning, t().bright, 0.45);
    let base = Style::new().fg(warm);
    let rows = wrap(&l.message, text_w);
    let total = l.message.chars().count().max(1) as f32;
    // Where the shine is, from 0 to 1, and the chars of the text before each row.
    let shine = shine.then(|| {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        (ms % 1400) as f32 / 1400.0 * 1.4 - 0.2
    });
    let mut before = 0usize;
    let mut out = Vec::new();
    for r in rows {
        let n = l.message[r.clone()].chars().count();
        let (spans, links) = styled_range(&l.message, r, &l.urls, &l.paint, base);
        let spans = match shine {
            Some(s) => {
                let mut v = Vec::new();
                let mut i = before;
                for sp in spans {
                    if sp.style.fg != Some(warm) {
                        i += sp.content.chars().count();
                        v.push(sp);
                        continue;
                    }
                    for ch in sp.content.chars() {
                        let d = (i as f32 / total - s).abs();
                        let k = (1.0 - d * 8.0).clamp(0.0, 1.0);
                        let mut st = sp.style.fg(theme::mix(t().bright, warm, k));
                        if k > 0.4 {
                            st = st.bold();
                        }
                        v.push(Span::styled(ch.to_string(), st));
                        i += 1;
                    }
                }
                v
            }
            None => spans,
        };
        before += n;
        out.push(text_row(
            vec![Span::raw("  "), Span::styled("┃ ", Style::new().fg(bar))],
            (spans, links),
        ));
    }
    out
}

// Your own message as soft pills: each row of the text on a faint tint with round ends, all
// rows of one width.
fn bubble(l: &model::Line, text_w: usize, c: Color) -> Vec<Row> {
    let rows = wrap(&l.message, text_w.saturating_sub(4).max(8));
    let bw = rows
        .iter()
        .map(|r| l.message[r.clone()].width())
        .max()
        .unwrap_or(0);
    let (a, b) = caps();
    let base = Style::new().fg(t().fg);
    let mut out = Vec::new();
    for r in rows {
        let w = l.message[r.clone()].width();
        let (spans, links) = styled_range(&l.message, r, &l.urls, &l.paint, base);
        let spans = spans
            .into_iter()
            .map(|s| {
                let st = if s.style.bg.is_none() {
                    s.style.bg(c)
                } else {
                    s.style
                };
                s.style(st)
            })
            .collect();
        let mut row = text_row(
            vec![
                Span::raw(" ".repeat(AVATAR_W - 2)),
                Span::styled(a, Style::new().bg(c)),
                Span::styled(" ", Style::new().bg(c)),
            ],
            (spans, links),
        );
        row.line
            .push_span(Span::styled(" ".repeat(bw - w + 1), Style::new().bg(c)));
        row.line.push_span(Span::styled(b, Style::new().bg(c)));
        out.push(row);
    }
    out
}

// The time is 5 cells with at least 3 cells of space before it.
fn time_w(timestamps: bool) -> usize {
    if timestamps { 8 } else { 0 }
}

// The 16 colors of WeeChat go to the colors of the theme, so the colors of bots fit it. An
// extended color stays a color of the terminal.
fn ink(i: crate::proto::Ink) -> Color {
    use crate::proto::Ink;
    match i {
        Ink::Ext(n) => Color::Indexed(n),
        Ink::Std(1 | 2) => t().dim,
        Ink::Std(3 | 4) => t().error,
        Ink::Std(5 | 6) => t().success,
        Ink::Std(7 | 8) => t().warning,
        Ink::Std(9 | 10) => t().accent,
        Ink::Std(11 | 12) => t().accent2,
        Ink::Std(13 | 14) => theme::mix(t().accent, t().success, 0.5),
        Ink::Std(15) => t().soft,
        Ink::Std(_) => t().bright,
    }
}

fn painted(base: Style, p: &crate::proto::Paint) -> Style {
    let mut s = base;
    if let Some(c) = p.fg {
        s = s.fg(ink(c));
    }
    if let Some(c) = p.bg {
        s = s.bg(ink(c));
    }
    for (on, m) in [
        (p.bold, Modifier::BOLD),
        (p.italic, Modifier::ITALIC),
        (p.underline, Modifier::UNDERLINED),
        (p.reverse, Modifier::REVERSED),
    ] {
        if on {
            s = s.add_modifier(m);
        }
    }
    s
}

// The spans of one row of a message: its colors, and the links over them. A link has a part
// on each row that it is on.
fn styled_range(
    s: &str,
    row: Range<usize>,
    urls: &[Range<usize>],
    paint: &[(Range<usize>, crate::proto::Paint)],
    base: Style,
) -> (Vec<Span<'static>>, Vec<Link>) {
    let link = Style::new()
        .fg(t().accent)
        .add_modifier(Modifier::UNDERLINED);
    let mut cuts = vec![row.start, row.end];
    for r in urls.iter().chain(paint.iter().map(|(r, _)| r)) {
        for c in [r.start, r.end] {
            if c > row.start && c < row.end {
                cuts.push(c);
            }
        }
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    let mut links: Vec<Link> = Vec::new();
    let mut col = 0;
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let text = &s[a..b];
        let width = text.width();
        let mut style = paint
            .iter()
            .find(|(r, _)| r.start <= a && a < r.end)
            .map_or(base, |(_, p)| painted(base, p));
        if let Some(u) = urls.iter().find(|u| u.start <= a && a < u.end) {
            style = style.patch(link);
            let url = s[u.clone()].to_string();
            match links.last_mut() {
                Some(l) if l.url == url && l.col + l.width == col => l.width += width,
                _ => links.push(Link {
                    col,
                    width,
                    url,
                    start: a == u.start,
                }),
            }
        }
        out.push(Span::styled(text.to_string(), style));
        col += width;
    }
    (out, links)
}

pub fn wrap(s: &str, w: usize) -> Vec<Range<usize>> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut rows = Vec::new();
    let (mut start, mut width, mut space) = (0, 0, None::<usize>);
    let mut k = 0;
    while k < chars.len() {
        let (idx, c) = chars[k];
        let cw = c.width().unwrap_or(0);
        if width + cw > w && width > 0 {
            if c == ' ' {
                rows.push(start..idx);
                k += 1;
                start = chars.get(k).map_or(s.len(), |c| c.0);
            } else if let Some(sp) = space.filter(|&sp| chars[sp].0 > start) {
                rows.push(start..chars[sp].0);
                k = sp + 1;
                start = chars.get(k).map_or(s.len(), |c| c.0);
            } else {
                rows.push(start..idx);
                start = idx;
            }
            width = 0;
            space = None;
            continue;
        }
        if c == ' ' {
            space = Some(k);
        }
        width += cw;
        k += 1;
    }
    if start < s.len() || rows.is_empty() {
        rows.push(start..s.len());
    }
    rows
}

fn fit_left(s: &str, w: usize) -> String {
    if s.width() <= w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let cw = c.width().unwrap_or(0);
        if used + cw + 1 > w {
            break;
        }
        out.push(c);
        used += cw;
    }
    out.push('+');
    out
}

// The nicks in groups by their mode. Returns the area and the name of each nick row.
fn draw_nicks(
    f: &mut Frame,
    b: &Buffer,
    filter: Option<&str>,
    area: Rect,
    skip: usize,
) -> Vec<(Rect, String)> {
    let block = panel(Line::from(vec![
        ititle(crate::icons::users(), "nicks"),
        Span::styled(format!("{} ", b.nicks.len()), Style::new().fg(t().dim)),
    ]));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let group = |p: &str| match p.chars().next() {
        Some('~' | '&' | '@') => ("operators", t().success),
        Some('%') => ("half-ops", t().accent),
        Some('+') => ("voiced", t().warning),
        _ => ("users", t().dim),
    };
    let width = inner.width as usize;
    let mut hits = Vec::new();
    let mut y = inner.y;
    let mut last = "";
    for n in b.nicks.iter().skip(skip) {
        let (name, color) = group(&n.prefix);
        if name != last {
            if y >= inner.bottom() {
                break;
            }
            let count = b
                .nicks
                .iter()
                .filter(|m| group(&m.prefix).0 == name)
                .count();
            let header = Line::from(vec![
                Span::styled(format!("{name} "), Style::new().fg(color).bold()),
                Span::styled(count.to_string(), Style::new().fg(t().dim)),
            ]);
            let gap = u16::from(!last.is_empty() && y + 1 < inner.bottom());
            f.render_widget(
                header,
                Rect {
                    y: y + gap,
                    height: 1,
                    ..inner
                },
            );
            y += 1 + gap;
            last = name;
        }
        if y >= inner.bottom() {
            break;
        }
        let r = Rect {
            y,
            height: 1,
            ..inner
        };
        let on = filter.is_some_and(|f| f.eq_ignore_ascii_case(&n.name));
        let line = Line::from(vec![
            Span::styled(
                format!("{:>1} ", n.prefix.chars().next().unwrap_or(' ')),
                Style::new().fg(color).bold(),
            ),
            Span::styled(
                fit_left(&n.name, width.saturating_sub(2)),
                Style::new().fg(nick_color(&n.name)),
            ),
        ]);
        let line = if on {
            line.style(Style::new().bg(t().overlay).bold())
        } else {
            line
        };
        f.render_widget(line, r);
        hits.push((r, n.name.clone()));
        y += 1;
    }
    hits
}

// Each line that mentions you, from each buffer, newest first, as the mentions view of tjatt.
// A click opens its buffer.
fn draw_mentions(f: &mut Frame, app: &mut App, area: Rect) {
    let mut all: Vec<(i64, String, String, String, String)> = Vec::new();
    let here = app.ui.mentions_here.then(|| app.current.clone()).flatten();
    for b in app
        .shown()
        .filter(|b| here.as_ref().is_none_or(|h| *h == b.full_name))
    {
        for l in b.lines.iter().filter(|l| l.highlight) {
            all.push((
                l.time,
                b.full_name.clone(),
                b.name().to_string(),
                l.nick.clone().unwrap_or_default(),
                model::strip_me(&l.message, &b.me).to_string(),
            ));
        }
    }
    all.sort_by_key(|m| std::cmp::Reverse(m.0));
    let current = app.current.clone();
    let block = panel(Line::from(vec![
        ititle(crate::icons::at(), "mentions"),
        Span::styled(format!("{} ", all.len()), Style::new().fg(t().dim)),
    ]));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if all.is_empty() {
        let p = Paragraph::new(Span::styled(
            "no one mentioned you",
            Style::new().fg(t().dim).italic(),
        ));
        f.render_widget(p, inner);
        return;
    }
    let width = inner.width as usize;
    let now = Local::now().timestamp();
    let mut y = inner.y;
    let skip = scroll_of(app, "mentions", area, all.len());
    if skip > 0 {
        f.render_widget(
            skipped(skip),
            Rect {
                x: area.right().saturating_sub(10),
                width: 5,
                height: 1,
                ..area
            },
        );
    }
    for (time, full, name, nick, msg) in all.into_iter().skip(skip) {
        if y + 2 > inner.bottom() {
            break;
        }
        // The buffer shows only when it is not the open one, and your nick at the start goes.
        let mut head = Vec::new();
        if Some(full.as_str()) != current.as_deref() {
            head.push(Span::styled(
                format!("{name} "),
                Style::new().fg(t().accent2).bold(),
            ));
        }
        head.extend([
            Span::styled(nick.clone(), Style::new().fg(nick_color(&nick))),
            Span::styled(format!(" · {}", age(now - time)), Style::new().fg(t().dim)),
        ]);
        let head = Line::from(head);
        let text = Line::from(Span::styled(fit_left(&msg, width), Style::new().fg(t().fg)));
        let r = Rect {
            y,
            height: 2,
            ..inner
        };
        f.render_widget(Paragraph::new(vec![head, text]), r);
        app.buffer_hits.push((r, full));
        y += 3;
    }
}

fn compact_count(n: u64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
        n if n >= 1_000 => format!("{:.1}k", n as f64 / 1e3),
        n => n.to_string(),
    }
}

pub fn duration(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

// The facts of a card in one row: author, length, views, date.
fn card_meta(c: &Card) -> Vec<String> {
    let mut v = Vec::new();
    if !c.author.is_empty() {
        v.push(c.author.clone());
    }
    if let Some(d) = c.duration {
        v.push(format!("▶ {}", duration(d)));
    }
    if let Some(n) = c.views {
        v.push(format!("{} views", compact_count(n)));
    }
    if !c.date.is_empty() {
        v.push(c.date.clone());
    }
    v
}

// Each link as a small card, newest first: the small copy of its image at the left, the site,
// the nick and the age, the title, the facts and some text. A click opens it.
fn draw_links(f: &mut Frame, app: &mut App, area: Rect) {
    let filter = app.nick_filter.clone();
    draw_link_cards(f, app, area, filter.as_deref(), true, "links");
}

fn draw_link_cards(
    f: &mut Frame,
    app: &mut App,
    area: Rect,
    filter: Option<&str>,
    clear_hint: bool,
    key: &str,
) {
    let Some(b) = app.buffer() else { return };
    let block = panel(match filter {
        Some(n) if clear_hint => Line::from(vec![
            title("links of"),
            Span::styled(format!("{n} "), Style::new().fg(nick_color(n)).bold()),
            Span::styled("Esc all ", Style::new().fg(t().dim)),
        ]),
        _ => Line::from(ititle(crate::icons::link(), "links")),
    });
    let inner = block.inner(area);
    f.render_widget(block, area);
    let width = inner.width as usize;
    let now = Local::now().timestamp();
    let mut cards: Vec<(String, String, i64)> = Vec::new();
    for l in b.lines.iter().rev().filter(|l| {
        filter.is_none_or(|f| l.nick.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(f)))
    }) {
        for r in l.urls.iter().rev() {
            let url = &l.message[r.clone()];
            // An image is in the images panel.
            if matches!(app.previews.get(url), Some(Preview::Image(_))) {
                continue;
            }
            if !cards.iter().any(|(u, _, _)| u == url) {
                cards.push((url.to_string(), l.nick.clone().unwrap_or_default(), l.time));
            }
        }
    }
    let mut y = inner.y;
    let mut hits = Vec::new();
    let skip = scroll_of(app, key, area, cards.len());
    if skip > 0 {
        f.render_widget(
            skipped(skip),
            Rect {
                x: area.right().saturating_sub(10),
                width: 5,
                height: 1,
                ..area
            },
        );
    }
    for (url, who, time) in cards.into_iter().skip(skip) {
        let shown = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
        let shown = shown.strip_prefix("www.").unwrap_or(shown);
        let (host, path) = shown.split_at(shown.find('/').unwrap_or(shown.len()));
        let (card, small) = match app.previews.get(&url) {
            Some(Preview::Card(c)) => (
                Some(&c.card),
                c.thumb
                    .as_ref()
                    .and_then(|t| t.mini.as_ref())
                    .map(|m| (m.cols, m.rows)),
            ),
            _ => (None, None),
        };
        let image = matches!(app.previews.get(&url), Some(Preview::Image(_)));
        // A narrow panel keeps its columns for the text.
        // A video site keeps its thumbnail also in a narrow panel.
        let small = small.filter(|_| width >= 40 || preview::is_video_site(&url));
        let gap = small.map_or(0, |(c, _)| c as usize + 1);
        let tw = width.saturating_sub(gap);
        let mut rows: Vec<Line> = Vec::new();
        let site = card.map_or(host.to_string(), |c| c.site.clone());
        let icon = if image {
            crate::icons::image()
        } else {
            crate::icons::site(&url, card.is_some_and(|c| c.video))
        };
        let mut head = vec![
            Span::styled(format!("{icon} "), Style::new().fg(t().accent)),
            Span::styled(fit_left(&site, tw / 2), Style::new().fg(t().accent2).bold()),
        ];
        let used: usize = head.iter().map(|s| s.width()).sum();
        head.push(Span::styled(
            fit_left(&format!("  {who}"), tw.saturating_sub(used + 6)),
            Style::new().fg(nick_color(&who)),
        ));
        head.push(Span::styled(
            format!(" · {}", age(now - time)),
            Style::new().fg(t().dim),
        ));
        rows.push(Line::from(head));
        match card {
            Some(c) => {
                rows.push(Line::from(Span::styled(
                    fit_left(&c.title, tw),
                    Style::new().fg(t().fg).bold(),
                )));
                let meta = card_meta(c);
                let more = if meta.is_empty() {
                    Span::styled(fit_left(&c.text, tw), Style::new().fg(t().soft))
                } else {
                    Span::styled(fit_left(&meta.join(" · "), tw), Style::new().fg(t().dim))
                };
                rows.push(Line::from(more));
            }
            None => rows.push(Line::from(Span::styled(
                fit_left(if path.is_empty() { host } else { path }, tw),
                Style::new().fg(t().accent).underlined(),
            ))),
        }
        let h = (rows.len() as u16).max(small.map_or(0, |(_, r)| r as u16));
        if y + h > inner.bottom() {
            break;
        }
        let r = Rect {
            y,
            height: h,
            ..inner
        };
        let text_area = Rect {
            x: r.x + gap as u16,
            width: r.width.saturating_sub(gap as u16),
            ..r
        };
        f.render_widget(Paragraph::new(rows), text_area);
        if let Some((c, rr)) = small
            && let Some(m) = app
                .previews
                .get_mut(&url)
                .and_then(Preview::thumb_mut)
                .and_then(|t| t.mini.as_mut())
        {
            let slot = Rect {
                x: r.x,
                y,
                width: c,
                height: rr as u16,
            };
            f.render_stateful_widget(StatefulImage::default(), slot, &mut m.proto);
            DRAWN.with_borrow_mut(|d| d.push(slot));
        }
        hits.push((r, url));
        y += h + 1;
    }
    if hits.is_empty() {
        let p = Paragraph::new(Span::styled(
            if filter.is_some() {
                "no links"
            } else {
                "no links yet"
            },
            Style::new().fg(t().dim).italic(),
        ));
        f.render_widget(p, inner);
    }
    // A click opens the popup of the link, a hint label opens the link.
    for (r, url) in hits {
        app.spots.push((r.x, r.y, Target::Url(url.clone())));
        app.hits.push((r, Target::Info(url)));
    }
}

pub fn age(secs: i64) -> String {
    match secs.max(0) {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}

// The three newest file transfers in one row, with their buttons.
fn draw_transfers(f: &mut Frame, app: &mut App, area: Rect) {
    app.xfer_hits.clear();
    if area.height == 0 {
        return;
    }
    f.render_widget(Block::new().style(Style::new().bg(t().surface)), area);
    let mut x = area.x + 1;
    let start = app.transfers.len().saturating_sub(3);
    let items = app.transfers[start..].to_vec();
    for tr in items {
        let mut spans: Vec<(Span<'static>, Option<XAct>)> = Vec::new();
        let who = Style::new().fg(nick_color(&tr.nick)).bold();
        let name = fit_left(&tr.name, 24);
        let size = transfer::human(tr.size);
        match (&tr.state, tr.incoming) {
            (transfer::State::Offered, _) => {
                spans.push((
                    Span::styled(format!("{} ", t().glyph), Style::new().fg(t().accent)),
                    None,
                ));
                spans.push((Span::styled(tr.nick.clone(), who), None));
                spans.push((
                    Span::styled(format!(" sends {name} {size} "), Style::new().fg(t().fg)),
                    None,
                ));
                spans.push((chip("accept", t().bg, t().success), Some(XAct::Accept)));
                spans.push((Span::raw(" "), None));
                spans.push((chip("no", t().bg, t().error), Some(XAct::Decline)));
            }
            (transfer::State::Running, true) => {
                spans.push((
                    Span::styled(format!("⇣ {name} from "), Style::new().fg(t().fg)),
                    None,
                ));
                spans.push((Span::styled(tr.nick.clone(), who), None));
                spans.push((Span::styled(" …", Style::new().fg(t().dim)), None));
            }
            (transfer::State::Running, false) => {
                spans.push((
                    Span::styled(format!("⇡ {name} {size} → "), Style::new().fg(t().fg)),
                    None,
                ));
                spans.push((Span::styled(tr.nick.clone(), who), None));
                spans.push((Span::styled(": waiting", Style::new().fg(t().dim)), None));
            }
            (transfer::State::Done(_), true) => {
                spans.push((
                    Span::styled(format!("✓ {name} "), Style::new().fg(t().success)),
                    None,
                ));
                spans.push((chip("open", t().bg, t().accent), Some(XAct::Open)));
            }
            (transfer::State::Done(_), false) => {
                spans.push((Span::styled("✓ ", Style::new().fg(t().success)), None));
                spans.push((Span::styled(tr.nick.clone(), who), None));
                spans.push((
                    Span::styled(format!(" has {name}"), Style::new().fg(t().fg)),
                    None,
                ));
            }
            (transfer::State::Failed(e), _) => {
                spans.push((
                    Span::styled(
                        fit_left(&format!("✗ {name}: {e}"), 48),
                        Style::new().fg(t().error),
                    ),
                    None,
                ));
            }
            (transfer::State::Declined, _) => {
                spans.push((
                    Span::styled(format!("— {name} declined"), Style::new().fg(t().dim)),
                    None,
                ));
            }
        }
        spans.push((
            Span::styled(" ×", Style::new().fg(t().dim)),
            Some(XAct::Dismiss),
        ));
        for (span, act) in spans {
            let w = span.width() as u16;
            if x + w > area.right() {
                return;
            }
            let r = Rect {
                x,
                width: w,
                ..area
            };
            f.render_widget(Line::from(span), r);
            if let Some(act) = act {
                app.xfer_hits.push((r, (tr.id, act)));
            }
            x += w;
        }
        x += 3;
    }
}

// The prompt before the input: the channel name, a chip or an icon, then " › ".
fn prompt(app: &App) -> (Span<'static>, Span<'static>) {
    let name = app.buffer().map_or("tjattui", |b| b.name());
    let color = match app.conn {
        Conn::Up(_) => t().accent,
        Conn::Connecting => t().warning,
        Conn::Down(_) => t().error,
    };
    // A narrow nick column gets an icon in place of the channel name.
    let narrow = app.ui.style != MsgStyle::Slack && nick_w(&app.ui) < 10;
    let p = if narrow {
        Span::styled(
            crate::icons::talk().to_string(),
            Style::new().fg(color).bold(),
        )
    } else if app.ui.input_chip {
        chip(name, t().bg, color)
    } else {
        Span::styled(name.to_string(), Style::new().fg(color).bold())
    };
    (p, Span::styled(" › ", Style::new().fg(t().accent2).bold()))
}

// Where WeeChat splits a long message, as char indexes: IRC allows 512 bytes for a line with
// ":nick!user@host PRIVMSG #chan :" and CRLF (RFC 1459, 2.3), and WeeChat splits at a space.
// The host is not known here, so 80 bytes are kept for it.
fn split_points(text: &str, chan: &str, me: &str) -> Vec<usize> {
    if text.starts_with('/') && !text.starts_with("/me ") {
        return Vec::new();
    }
    let limit = 512usize
        .saturating_sub(2 + 1 + me.len() + 80 + 9 + chan.len() + 2)
        .max(100);
    let mut out = Vec::new();
    let (mut start, mut bytes) = (0usize, 0usize);
    let mut last_space: Option<(usize, usize)> = None;
    for (ci, (bi, c)) in text.char_indices().enumerate() {
        if bi - bytes + c.len_utf8() > limit {
            let (cut_c, cut_b) = last_space.filter(|&(c0, _)| c0 > start).unwrap_or((ci, bi));
            out.push(cut_c);
            start = cut_c;
            bytes = cut_b;
            last_space = None;
        }
        if c == ' ' {
            last_space = Some((ci + 1, bi + 1));
        }
    }
    out
}

// The input in rows of w cells: each part of a split message starts on a new row. Returns the
// rows as (part, chars), and the row and the column of the cursor.
// A row of the input: the part that starts on it, and its text.
type InputRow = (Option<usize>, String);

fn input_rows(app: &App, w: usize) -> (Vec<InputRow>, (usize, usize)) {
    let (chan, me) = app.buffer().map_or(("", ""), |b| (b.name(), b.me.as_str()));
    let splits = split_points(&app.input, chan, me);
    let w = w.max(4);
    let mut rows: Vec<InputRow> = vec![(None, String::new())];
    let mut col = 0;
    let mut cur = (0, 0);
    let mut part = 0;
    for (i, c) in app.input.chars().enumerate() {
        if splits.contains(&i) {
            part += 1;
            rows.push((Some(part), String::new()));
            col = 0;
        }
        let cw = c.width().unwrap_or(0);
        if col + cw > w {
            rows.push((None, String::new()));
            col = 0;
        }
        if i == app.cursor {
            cur = (rows.len() - 1, col);
        }
        rows.last_mut().unwrap().1.push(c);
        col += cw;
    }
    if app.cursor >= app.input.chars().count() {
        if col >= w {
            rows.push((None, String::new()));
            col = 0;
        }
        cur = (rows.len() - 1, col);
    }
    (rows, cur)
}

// The rows that the input needs in a width, at most 6.
pub fn input_height(app: &App, width: u16) -> u16 {
    let (p, s) = prompt(app);
    let w = (width as usize).saturating_sub(p.width() + s.width() + 4);
    (input_rows(app, w).0.len() as u16).clamp(1, 6)
}

fn draw_input(f: &mut Frame, app: &mut App, area: Rect) {
    let (prompt, sep) = prompt(app);
    let name = app.buffer().map_or("tjattui", |b| b.name());
    let prompt_w = prompt.width() + sep.width();
    let avail = (area.width as usize).saturating_sub(prompt_w + 4);
    let (rows, (cr, cc)) = input_rows(app, avail);
    let parts = rows.iter().filter(|r| r.0.is_some()).count() + 1;
    let h = area.height.max(1) as usize;
    let top = (cr + 1).saturating_sub(h);
    let mut lines: Vec<Line> = Vec::new();
    let mut part = 0;
    for (i, (start, text)) in rows.iter().enumerate() {
        if let Some(p) = start {
            part = *p;
        }
        if i < top || i >= top + h {
            continue;
        }
        let lead = if i == 0 {
            vec![prompt.clone(), sep.clone()]
        } else if start.is_some() {
            vec![
                Span::raw(" ".repeat(prompt_w.saturating_sub(2))),
                Span::styled("✂ ", Style::new().fg(t().accent2)),
            ]
        } else {
            vec![Span::raw(" ".repeat(prompt_w))]
        };
        let color = if part % 2 == 0 {
            t().bright
        } else {
            theme::mix(t().accent2, t().bright, 0.55)
        };
        let mut spans = lead;
        spans.push(Span::styled(text.clone(), Style::new().fg(color)));
        lines.push(Line::from(spans));
    }
    if app.input.is_empty() {
        lines = vec![Line::from(vec![
            prompt.clone(),
            sep.clone(),
            Span::styled(
                format!("message {name} {}", t().glyph),
                Style::new().fg(t().dim).italic(),
            ),
        ])];
    }
    if parts > 1
        && let Some(last) = lines.last_mut()
    {
        let used = last.width();
        let label = format!("{parts} messages");
        let pad = (area.width as usize).saturating_sub(used + label.width() + 6);
        last.push_span(Span::raw(" ".repeat(pad)));
        last.push_span(chip(label, t().bg, t().accent2));
    }
    f.render_widget(
        Paragraph::new(lines)
            .style(Style::new().bg(t().overlay))
            .block(Block::new().padding(Padding::horizontal(2))),
        area,
    );
    // A click on the prompt opens the switcher.
    app.hits.push((
        Rect {
            x: area.x,
            width: (prompt_w as u16 + 2).min(area.width),
            height: 1,
            ..area
        },
        Target::Switcher,
    ));
    // Round ends on each row of the field.
    let (l, r) = caps();
    let buf = f.buffer_mut();
    for y in area.top()..area.bottom() {
        buf[(area.x, y)].set_symbol(l).set_bg(t().overlay);
        buf[(area.right() - 1, y)].set_symbol(r).set_bg(t().overlay);
    }
    f.set_cursor_position((
        area.x + 2 + prompt_w as u16 + cc as u16,
        area.y + (cr - top) as u16,
    ));
}

fn draw_settings(f: &mut Frame, app: &App, area: Rect) {
    let section = |s: &str| {
        ListItem::new(Line::from(Span::styled(
            s.to_string(),
            Style::new().fg(t().accent).bold(),
        )))
    };
    let check = |on: bool| {
        if on {
            Span::styled("[x] ", Style::new().fg(t().success).bold())
        } else {
            Span::styled("[ ] ", Style::new().fg(t().dim))
        }
    };
    let mut items = vec![section("display")];
    for (i, (label, key)) in TOGGLES.iter().enumerate() {
        items.push(ListItem::new(Line::from(vec![
            Span::raw(" "),
            check(app.toggle_value(i)),
            Span::styled(format!("{label:<36}"), Style::new().fg(t().fg)),
            Span::styled(*key, Style::new().fg(t().dim)),
        ])));
    }
    items.push(ListItem::new(Line::from(vec![
        Span::raw(" "),
        chip(app.ui.style.name(), t().bg, t().accent2),
        Span::styled(format!(" {:<30}", "message style"), Style::new().fg(t().fg)),
        Span::styled("Enter: slack, rail, classic", Style::new().fg(t().dim)),
    ])));
    items.push(ListItem::new(Line::from(vec![
        Span::raw(" "),
        chip(app.ui.image_size.name(), t().bg, t().accent2),
        Span::styled(format!(" {:<30}", "image size"), Style::new().fg(t().fg)),
        Span::styled("Enter: small, medium, large", Style::new().fg(t().dim)),
    ])));
    let (name, icon) = app.identity();
    let cursor_row = app.settings.unwrap_or(0);
    for (row, label, value) in [(NAME_ROW, "name", name), (ICON_ROW, "icon", icon)] {
        let edit = app.editing.as_ref().filter(|_| cursor_row == row);
        let value = match edit {
            Some(text) => Span::styled(
                format!(" {text}▏"),
                Style::new().fg(t().bright).bg(t().overlay).bold(),
            ),
            None => chip(value, t().bg, t().accent),
        };
        let hint = if edit.is_some() {
            "type, Enter: keep, Esc: back"
        } else {
            "Enter: edit"
        };
        let pad = 30usize.saturating_sub(value.width());
        items.push(ListItem::new(Line::from(vec![
            Span::raw(" "),
            value,
            Span::styled(format!(" {label:<pad$}"), Style::new().fg(t().fg)),
            Span::styled(hint, Style::new().fg(t().dim)),
        ])));
    }
    items.push(ListItem::new(""));
    items.push(section("sidebar panels"));
    for p in PANELS {
        let on = app.ui.panels.iter().any(|q| q == p);
        items.push(ListItem::new(Line::from(vec![
            Span::raw(" "),
            check(on),
            Span::styled(format!("{p:<36}"), Style::new().fg(t().fg)),
            Span::styled("drag the title to move it", Style::new().fg(t().dim)),
        ])));
    }
    items.push(ListItem::new(""));
    items.push(section("buffers"));
    for b in app.settings_buffers() {
        let shown = !app.ui.hidden_buffers.contains(&b.full_name);
        items.push(ListItem::new(Line::from(vec![
            Span::raw(" "),
            check(shown),
            Span::styled(format!("{:>2} ", b.number), Style::new().fg(t().dim)),
            Span::styled(format!("{:<25}", b.name()), Style::new().fg(t().fg)),
            Span::styled(b.full_name.clone(), Style::new().fg(t().dim)),
        ])));
    }
    let cursor = app.settings.unwrap_or(0);
    // The list has section rows and empty rows that the cursor skips.
    let selected = if cursor <= ICON_ROW {
        cursor + 1
    } else if cursor < PANEL_ROW + PANELS.len() {
        cursor + 3
    } else {
        cursor + 5
    };
    let mut block = panel(title("settings"));
    if let Some(n) = &app.notice {
        block = block.title_bottom(Line::from(Span::styled(
            format!(" {n} "),
            Style::new().fg(t().dim),
        )));
    }
    let list = List::new(items)
        .block(block)
        .highlight_style(Style::new().bg(t().overlay).add_modifier(Modifier::BOLD));
    let mut state = ListState::default().with_selected(Some(selected));
    let keys_w = if area.width >= 100 { 50 } else { 0 };
    let [left, right] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(keys_w)])
        .spacing(if keys_w > 0 { 1 } else { 0 })
        .areas(area);
    f.render_stateful_widget(list, left, &mut state);
    if keys_w > 0 {
        let rows: Vec<Line> = KEYS
            .iter()
            .map(|(k, what)| {
                Line::from(vec![
                    Span::styled(format!("{k:<16}"), Style::new().fg(t().accent).bold()),
                    Span::styled(*what, Style::new().fg(t().fg)),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(rows).block(panel(title("keys"))), right);
    }
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let keys: &[(&str, &str)] = if app.settings.is_some() {
        &[
            ("Up/Down", "move"),
            ("Space", "toggle"),
            ("Esc", "close"),
            ("C-c", "quit"),
        ]
    } else if app.hint.is_some() {
        &[
            ("a-z", "open"),
            ("A-Z", "in browser"),
            ("Enter", "newest link"),
            ("Esc", "cancel"),
        ]
    } else if app.menu {
        &[("a-z", "choose"), ("Esc", "close")]
    } else if app.player.is_some() {
        &[
            ("M-v", "full screen"),
            ("M-p", "pause"),
            ("Esc", "stop the video"),
            ("C-k", "jump"),
            ("F1", "help"),
        ]
    } else {
        &[
            ("C-k", "jump"),
            ("M-a", "activity"),
            ("C-o", "hints"),
            ("M-u", "nick links"),
            ("F2", "side"),
            ("F5", "dash"),
            ("F6", "theme"),
            ("F10", "menu"),
            ("F1", "help"),
            ("C-c", "quit"),
        ]
    };
    let mut spans = Vec::new();
    for (k, label) in keys {
        spans.push(chip(*k, t().accent, t().overlay));
        spans.push(Span::styled(
            format!(" {label}  "),
            Style::new().fg(t().dim),
        ));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
    let mut right = Vec::new();
    if let Some((msg, at)) = &app.toast
        && at.elapsed().as_secs() < 6
    {
        right.push(Span::styled(
            format!("{msg}   "),
            Style::new().fg(t().warning).bold(),
        ));
    }
    right.push(Span::styled(
        format!("{} {}", t().glyph, t().name),
        Style::new().fg(t().accent2),
    ));
    if let Conn::Up(v) = &app.conn {
        right.push(Span::styled(
            format!("  weechat {v}"),
            Style::new().fg(t().dim),
        ));
    }
    f.render_widget(Paragraph::new(Line::from(right).right_aligned()), area);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_query_that_lowercase_shortens() {
        let spans = marked("ßß", "ẞ", 10);
        assert_eq!(spans[1].content, "ß");
    }

    #[test]
    fn wraps_on_spaces() {
        let s = "hello there world";
        let rows: Vec<&str> = wrap(s, 11).into_iter().map(|r| &s[r]).collect();
        assert_eq!(rows, vec!["hello there", "world"]);
    }

    #[test]
    fn wraps_long_words() {
        let s = "abcdefghij";
        let rows: Vec<&str> = wrap(s, 4).into_iter().map(|r| &s[r]).collect();
        assert_eq!(rows, vec!["abcd", "efgh", "ij"]);
    }

    #[test]
    fn wraps_empty() {
        assert_eq!(wrap("", 5), vec![0..0]);
    }

    #[test]
    fn fits_names() {
        assert_eq!(fit_left("styrelserummet", 8), "styrels+");
        assert_eq!(fit_left("tugg", 8), "tugg");
    }

    fn text(l: &Line) -> String {
        l.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    fn card() -> Preview {
        use crate::preview::Card;
        Preview::card(Card {
            site: "h".into(),
            title: "A page".into(),
            text: "About it".into(),
            ..Card::default()
        })
    }

    #[test]
    fn splits_long_input() {
        let text = "word ".repeat(200);
        let cuts = split_points(&text, "#chan", "me");
        assert!(!cuts.is_empty());
        // Each cut is after a space, and no part is longer than the limit.
        let chars: Vec<char> = text.chars().collect();
        let mut start = 0;
        for &c in &cuts {
            assert_eq!(chars[c - 1], ' ');
            assert!(c - start <= 512);
            start = c;
        }
        assert!(split_points("/join #x", "#chan", "me").is_empty());
        assert!(split_points("short", "#chan", "me").is_empty());
    }

    fn style(style: MsgStyle) -> UiConfig {
        UiConfig {
            style,
            air: Air::Speaker,
            ..UiConfig::default()
        }
    }

    #[test]
    fn adds_preview_rows() {
        use crate::preview::tests;
        let b = tests::buffer(&["see http://h/a", "http://h/i.png"]);
        let mut cache = Cache::default();
        cache.insert("http://h/a".into(), card());
        cache.insert("http://h/i.png".into(), tests::image());
        let ui = UiConfig {
            hide_image_urls: false,
            ..style(MsgStyle::Classic)
        };
        let chat = chat_rows(&b, 80, 20, 0, &ui, &cache, ChatOpts::default());
        let rows = chat.rows;
        assert_eq!(rows.len(), 20);
        assert!(text(&rows[9]).contains("see http://h/a"));
        assert!(text(&rows[10]).trim_end().ends_with("▎ \u{f0ac} h"));
        assert!(text(&rows[11]).trim_end().ends_with("▎ A page"));
        assert!(text(&rows[12]).trim_end().ends_with("▎ About it"));
        assert!(text(&rows[13]).contains("http://h/i.png"));
        let slot = |row| {
            (
                row,
                "http://h/i.png".to_string(),
                6,
                crate::preview::IMAGE_COLS,
                false,
                None,
            )
        };
        assert_eq!(chat.slots, vec![slot(14)]);
        assert_eq!(chat.urls, vec!["http://h/i.png", "http://h/a"]);
        let chat = chat_rows(&b, 80, 8, 0, &ui, &cache, ChatOpts::default());
        assert_eq!(chat.slots, vec![slot(2)]);
        let chat = chat_rows(&b, 80, 8, 1, &ui, &cache, ChatOpts::default());
        let (row, _, n, _, _, cut) = chat.slots[0].clone();
        assert_eq!((row, n, cut), (3, 5, Some(false)));
        let chat = chat_rows(&b, 80, 4, 0, &ui, &cache, ChatOpts::default());
        let (row, _, n, _, _, cut) = chat.slots[0].clone();
        assert_eq!((row, n, cut), (0, 4, Some(true)));
        let chat = chat_rows(&b, 80, 3, 0, &ui, &cache, ChatOpts::default());
        assert_eq!(chat.urls, vec!["http://h/i.png"]);
    }

    #[test]
    fn draws_nick_rail() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["hi", "see http://h/a", "yo"]);
        for (l, n) in b.lines.iter_mut().zip(["ann", "ann", "bob"]) {
            l.nick = Some(n.into());
        }
        let mut cache = Cache::default();
        cache.insert("http://h/a".into(), card());
        let ui = style(MsgStyle::Rail);
        let chat = chat_rows(&b, 60, 7, 0, &ui, &cache, ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert!(rows[0].starts_with("       ann ▎hi "));
        assert_eq!(rows[1], "           ▎see http://h/a");
        assert_eq!(rows[2].trim_end(), "           ▎▎ \u{f0ac} h");
        assert_eq!(rows[3].trim_end(), "           ▎▎ A page");
        assert_eq!(rows[4].trim_end(), "           ▎▎ About it");
        assert_eq!(rows[5], "");
        assert!(rows[6].starts_with("       bob ▎yo "));
        for r in [&rows[0], &rows[6]] {
            assert_eq!(r.width(), 60);
        }
        assert_eq!(
            chat.nicks,
            vec![(0, 7, 3, "ann".to_string()), (6, 7, 3, "bob".to_string())]
        );
        let ui = UiConfig {
            timestamps: false,
            ..ui
        };
        let chat = chat_rows(&b, 60, 7, 0, &ui, &cache, ChatOpts::default());
        assert_eq!(text(&chat.rows[6]), "       bob ▎yo");
    }

    #[test]
    fn draws_bubbles() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["hello there"]);
        b.lines[0].nick = Some("me".into());
        b.lines[0].own = true;
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let chat = chat_rows(&b, 60, 2, 0, &ui, &Cache::default(), ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert_eq!(rows[1], "  \u{e0b6} hello there \u{e0b4}");
    }

    #[test]
    fn draws_reactions() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["hi", "ann: 👍"]);
        for (l, n) in b.lines.iter_mut().zip(["ann", "bob"]) {
            l.nick = Some(n.into());
        }
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let chat = chat_rows(&b, 60, 4, 0, &ui, &Cache::default(), ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert!(!rows.iter().any(|r| r.contains("ann: 👍")));
        assert!(rows[3].contains("👍 1"), "{rows:?}");
        assert_eq!(chat.reacts[0].3, "ann: 👍");
    }

    #[test]
    fn groups_like_slack() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["hi", "see http://h/a", "yo", "--> ann joined"]);
        for (l, n) in b.lines.iter_mut().zip(["ann", "ann", "bob", ""]) {
            l.nick = (!n.is_empty()).then(|| n.into());
        }
        b.lines[3].kind = Kind::Event;
        b.lines[3].prefix = "-->".into();
        let mut cache = Cache::default();
        cache.insert("http://h/a".into(), card());
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let chat = chat_rows(&b, 60, 10, 0, &ui, &cache, ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert_eq!(rows[0], " \u{f004}  \u{e0b6}ann\u{e0b4}");
        assert_eq!(rows[1], "    hi");
        assert_eq!(rows[2], "    see http://h/a");
        assert_eq!(rows[3].trim_end(), "    ▎ \u{f0ac} h");
        assert_eq!(rows[6], "");
        assert_eq!(rows[7], " \u{f004}  \u{e0b6}bob\u{e0b4}");
        assert_eq!(rows[8], "    yo");
        assert_eq!(rows[9], "  → --> ann joined");
        assert_eq!(
            chat.nicks,
            vec![(0, 0, 9, "ann".to_string()), (7, 0, 9, "bob".to_string())]
        );
        assert_eq!(chat.links[0].1.col, 8);
    }

    #[test]
    fn finds_link_cells() {
        use crate::preview::tests;
        let b = tests::buffer(&["see http://h/abcdefgh ok"]);
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Classic)
        };
        let chat = chat_rows(
            &b,
            12 + 1 + 16,
            3,
            0,
            &ui,
            &Cache::default(),
            ChatOpts::default(),
        );
        let url = "http://h/abcdefgh".to_string();
        let link = |col, width, start| Link {
            col,
            width,
            url: url.clone(),
            start,
        };
        assert_eq!(
            chat.links,
            vec![(1, link(12 + 1, 16, true)), (2, link(12 + 1, 1, false)),]
        );
    }

    #[test]
    fn hides_image_links() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["look http://h/i.png wow", "http://h/i.png"]);
        for l in &mut b.lines {
            l.nick = Some("ann".into());
        }
        let mut cache = Cache::default();
        cache.insert("http://h/i.png".into(), tests::image());
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let chat = chat_rows(&b, 60, 14, 0, &ui, &cache, ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert_eq!(rows[0], " \u{f004}  \u{e0b6}ann\u{e0b4}");
        assert_eq!(rows[1], "    look wow");
        assert!(!rows.iter().any(|r| r.contains("http://")));
        // The second line is only the image: no text row, just its slot.
        assert_eq!(chat.slots.len(), 2);
        assert_eq!(chat.slots[0].0, 2);
        assert_eq!(chat.slots[1].0, 8);
        assert!(chat.links.is_empty());
    }

    #[test]
    fn folds_events_and_marks_new() {
        use crate::preview::tests;
        let mut b = tests::buffer(&[
            "hi",
            "ann (a@h) has joined",
            "bob (b@h) has joined",
            "carl (c@h) has quit",
            "yo",
        ]);
        for (i, l) in b.lines.iter_mut().enumerate() {
            l.time = i as i64 * 60;
            l.nick = Some("dan".into());
            if (1..=3).contains(&i) {
                l.kind = Kind::Event;
                l.prefix = if i == 3 { "<--" } else { "-->" }.into();
                l.nick = None;
            }
        }
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let opts = ChatOpts {
            marker: Some(180),
            ..ChatOpts::default()
        };
        let chat = chat_rows(&b, 60, 6, 0, &ui, &Cache::default(), opts);
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert_eq!(rows[0], " \u{f004}  \u{e0b6}dan\u{e0b4}");
        assert_eq!(rows[1], "    hi");
        assert_eq!(rows[2], "    ⇄ 2 joined, 1 left: ann, bob, carl");
        assert!(rows[3].contains("new messages"));
        assert_eq!(rows[4], " \u{f004}  \u{e0b6}dan\u{e0b4}");
        assert_eq!(rows[5], "    yo");
    }

    #[test]
    fn jumps_to_a_line() {
        use crate::preview::tests;
        let msgs: Vec<String> = (0..40).map(|i| format!("line {i}")).collect();
        let mut b = tests::buffer(&msgs.iter().map(String::as_str).collect::<Vec<_>>());
        for (i, l) in b.lines.iter_mut().enumerate() {
            l.time = i as i64;
        }
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Classic)
        };
        let opts = ChatOpts {
            jump: Some((5, "line 5")),
            flash: Some((5, "line 5")),
            ..ChatOpts::default()
        };
        let chat = chat_rows(&b, 40, 10, 0, &ui, &Cache::default(), opts);
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert!(chat.scroll > 0);
        let at = rows.iter().position(|r| r.ends_with("line 5")).unwrap();
        assert!((4..=6).contains(&at), "line 5 is at row {at}");
        assert_eq!(chat.rows[at].style.bg, Some(t().mention));
    }

    #[test]
    fn paints_colors_under_links() {
        use crate::proto::{Ink, Paint};
        let msg = "hi red http://h/x ok";
        let red = Paint {
            fg: Some(Ink::Std(4)),
            ..Paint::default()
        };
        let paint = vec![(3..6, red), (7..12, red)];
        let urls = crate::proto::find_urls(msg);
        let (spans, links) = styled_range(msg, 0..msg.len(), &urls, &paint, Style::new());
        let red_span = spans.iter().find(|s| s.content == "red").unwrap();
        assert_eq!(red_span.style.fg, Some(t().error));
        assert!(
            spans
                .iter()
                .filter(|s| s.content.starts_with("http") || s.content.starts_with("/x"))
                .all(|s| s.style.fg == Some(t().accent))
        );
        assert_eq!(links.len(), 1);
        assert_eq!((links[0].col, links[0].width), (7, 10));
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, msg);
    }

    #[test]
    fn formats_card_facts() {
        use crate::preview::Card;
        let c = Card {
            author: "Daniel".into(),
            duration: Some(3725),
            views: Some(12_400),
            date: "2026-12-18".into(),
            ..Card::default()
        };
        assert_eq!(
            card_meta(&c),
            vec!["Daniel", "▶ 1:02:05", "12.4k views", "2026-12-18"]
        );
        assert_eq!(duration(222), "3:42");
    }

    #[test]
    fn fits_image_cells() {
        let font = FontSize {
            width: 10,
            height: 20,
        };
        assert_eq!(fit_cells((1000, 500), (100, 50), font), (100, 25));
        assert_eq!(fit_cells((100, 1000), (100, 50), font), (10, 50));
        assert_eq!(fit_cells((1, 1), (0, 0), font), (0, 0));
    }

    #[test]
    fn ages() {
        assert_eq!(age(5), "5s");
        assert_eq!(age(125), "2m");
        assert_eq!(age(7200), "2h");
        assert_eq!(age(200000), "2d");
    }
}
