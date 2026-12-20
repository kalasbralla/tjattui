use std::collections::HashSet;
use std::ops::Range;

use chrono::{Local, TimeZone};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Padding, Paragraph, Sparkline};
use ratatui_image::{FilterType, FontSize, Resize, StatefulImage};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{App, Conn, MENU, TOGGLES, Target, hint_label};
use crate::config::UiConfig;
use crate::model::{self, Buffer, Kind};
use crate::preview::{Cache, IMAGE_COLS, Preview};

pub const KEYS: [(&str, &str); 23] = [
    ("C-n / C-p", "next / previous buffer"),
    ("M-Up / M-Down", "previous / next buffer"),
    ("M-1 .. M-0", "buffer 1 to 10"),
    ("M-a", "next buffer with activity"),
    ("M-h", "hide the buffer"),
    ("PgUp / PgDn", "scroll, also the wheel"),
    ("Tab", "complete a nick"),
    ("C-o", "hints on the links and images"),
    ("  a-z", "open the link, or view the image"),
    ("  A-Z", "open in the browser"),
    ("  C-o / Enter", "open the newest link"),
    ("click", "open a link, or view an image"),
    ("o / Esc", "image view: browser / close"),
    ("M-u", "links of the nick at the cursor"),
    ("click nick", "links of that nick"),
    ("Esc", "all links again"),
    ("F1", "settings and keys"),
    ("F2", "sideboard: nicks and links"),
    ("F3", "buffer list"),
    ("F4", "minimal mode"),
    ("F5", "dashboard: stat row"),
    ("F10, click ≡", "open the menu"),
    ("C-c, /quit", "quit"),
];
use crate::theme::{self, Theme};

const NICK_W: usize = 12;
const GUTTER: usize = 5 + 1 + NICK_W + 1;
const RAIL_W: usize = 11;
const RAIL: &str = "▏";
// Smaller windows are minimal. Wider windows get the gallery column.
const COMPACT_W: u16 = 90;
const COMPACT_H: u16 = 16;
const WIDE_W: u16 = 170;
const GALLERY_W: u16 = IMAGE_COLS + 2;

fn t() -> &'static Theme {
    theme::get()
}

fn nick_color(nick: &str) -> Color {
    t().nick(nick)
}

fn panel<'a>(title: impl Into<Line<'a>>) -> Block<'a> {
    Block::new()
        .title(title)
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(t().bg).fg(t().fg))
}

fn title(s: &str) -> Span<'static> {
    Span::styled(format!(" {s}"), Style::new().fg(t().fg).bold())
}

pub fn draw(f: &mut Frame, app: &mut App) {
    app.hits.clear();
    app.spots.clear();
    app.nick_rect = None;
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
    draw_hints(f, app);
    draw_menu(f, app);
    draw_viewer(f, app);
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
        .title(title("menu"))
        .border_style(Style::new().fg(t().subtle))
        .style(Style::new().bg(t().overlay).fg(t().fg));
    let inner = block.inner(rect);
    let n = MENU.len();
    let rows: Vec<Line> = MENU
        .iter()
        .enumerate()
        .map(|(i, (label, key))| {
            let pad = (inner.width as usize).saturating_sub(5 + label.width() + key.width());
            Line::from(vec![
                Span::styled(
                    format!(" {} ", hint_label(i, n)),
                    Style::new().fg(t().bg).bg(t().warning).bold(),
                ),
                Span::raw(" "),
                Span::styled(*label, Style::new().fg(t().fg)),
                Span::raw(" ".repeat(pad)),
                Span::styled(*key, Style::new().fg(t().subtle)),
            ])
        })
        .collect();
    f.render_widget(Clear, rect);
    f.render_widget(Paragraph::new(rows).block(block), rect);
    app.menu_rect = Some(inner);
}

fn draw_viewer(f: &mut Frame, app: &mut App) {
    let font = app.font_size();
    let Some(v) = app.viewer.as_mut() else { return };
    let area = f.area();
    let block = Block::new()
        .title(Line::from(vec![
            title("image"),
            Span::styled(
                format!(
                    "  {}",
                    fit_left(&v.url, (area.width as usize).saturating_sub(12))
                ),
                Style::new().fg(t().subtle),
            ),
        ]))
        .title_bottom(Line::from(vec![
            Span::styled(" o", Style::new().fg(t().accent).bold()),
            Span::styled(" browser   ", Style::new().fg(t().subtle)),
            Span::styled("Esc", Style::new().fg(t().accent).bold()),
            Span::styled(" close ", Style::new().fg(t().subtle)),
        ]))
        .padding(Padding::uniform(1))
        .style(Style::new().bg(t().bg).fg(t().fg));
    let inner = block.inner(area);
    f.render_widget(Clear, area);
    f.render_widget(block, area);
    let (w, h) = fit_cells(v.size, (inner.width, inner.height), font);
    let slot = Rect {
        x: inner.x + (inner.width - w) / 2,
        y: inner.y + (inner.height - h) / 2,
        width: w,
        height: h,
    };
    f.render_stateful_widget(
        StatefulImage::default().resize(Resize::Scale(Some(FilterType::Triangle))),
        slot,
        &mut v.proto,
    );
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

fn draw_main(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.compact = app.ui.minimal || area.width < COMPACT_W || area.height < COMPACT_H;
    let wide = area.width >= WIDE_W;
    if app.compact && app.settings.is_none() {
        f.render_widget(Block::new().style(Style::new().bg(t().bg)), area);
        let [chat, input] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
        let [input, button] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Length(3)]).areas(input);
        draw_chat(f, app, chat);
        draw_input(f, app, input);
        f.render_widget(Block::new().style(Style::new().bg(t().overlay)), button);
        menu_button(f, app, button.x + 1, button.y);
        return;
    }
    f.render_widget(Block::new().style(Style::new().bg(t().surface)), area);
    let area = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };
    // A wide window shows the stats in the gallery column.
    let stats_h = if app.ui.stats && !wide && app.settings.is_none() && area.height >= 24 {
        3
    } else {
        0
    };
    let [header, _, stats, _, body, _, input, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(stats_h),
        Constraint::Length(if stats_h > 0 { 1 } else { 0 }),
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    draw_header(f, app, header);
    menu_button(f, app, header.x, header.y);
    if stats_h > 0
        && let Some(b) = app.buffer()
    {
        draw_stats(f, b, stats);
    }

    if app.settings.is_some() {
        draw_settings(
            f,
            app,
            Rect {
                height: body.height + 2,
                ..body
            },
        );
        draw_footer(f, app, footer);
        return;
    }

    let list_w = if app.ui.buffer_list { 25 } else { 0 };
    // The sideboard shows when the chat keeps at least 40 columns.
    let side = app.ui.side_panels && body.width >= list_w + 35 + 40;
    let gallery = side && wide;
    let [list, chat, right, extra] = Layout::horizontal([
        Constraint::Length(if app.ui.buffer_list { 24 } else { 0 }),
        Constraint::Fill(1),
        Constraint::Length(if side { 34 } else { 0 }),
        Constraint::Length(if gallery { GALLERY_W } else { 0 }),
    ])
    .spacing(1)
    .areas(body);
    if gallery {
        let stats_h = if app.ui.stats { 6 } else { 0 };
        let [images, _, stats] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(if stats_h > 0 { 1 } else { 0 }),
            Constraint::Length(stats_h),
        ])
        .areas(extra);
        draw_gallery(f, app, images);
        if stats_h > 0
            && let Some(b) = app.buffer()
        {
            draw_side_stats(f, b, stats);
        }
    }
    if app.ui.buffer_list {
        draw_buffers(f, app, list);
    }
    draw_chat(f, app, chat);
    if side && let Some(b) = app.buffer() {
        let [nicks, links] = Layout::vertical([Constraint::Percentage(45), Constraint::Fill(1)])
            .spacing(1)
            .areas(right);
        let filter = app.nick_filter.as_deref();
        let rect = draw_nicks(f, b, filter, nicks);
        draw_links(f, b, filter, links);
        app.nick_rect = Some(rect);
    }
    draw_input(f, app, input);
    draw_footer(f, app, footer);
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let name = app.buffer().map_or("", |b| b.full_name.as_str());
    let left = Line::from(vec![
        Span::raw("  "),
        Span::styled("tjattui", Style::new().fg(t().accent).bold()),
        Span::styled("  /  ", Style::new().fg(t().subtle)),
        Span::styled(name.to_string(), Style::new().fg(t().fg)),
    ]);
    let (dot, label) = match &app.conn {
        Conn::Connecting => (t().warning, "connecting".to_string()),
        Conn::Up(_) => (t().success, "connected".to_string()),
        Conn::Down(r) => (t().error, format!("down: {r}")),
    };
    let right = Line::from(vec![
        Span::styled(" ", Style::new().bg(dot)),
        Span::styled(format!(" {label}   "), Style::new().fg(t().muted)),
        Span::styled(
            Local::now().format("%H:%M").to_string(),
            Style::new().fg(t().fg).bold(),
        ),
    ])
    .right_aligned();
    let right_w = right.width() as u16;
    let [l, r] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(right_w.min(area.width / 2 + 20)),
    ])
    .areas(area);
    f.render_widget(Paragraph::new(left), l);
    f.render_widget(Paragraph::new(right), r);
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
    let block = panel(title("stats"));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let cell = |value: usize, name: &str, color: Color| {
        let v = value.to_string();
        let pad = 12usize.saturating_sub(v.len() + 1 + name.len());
        vec![
            Span::styled(v, Style::new().fg(color).bold()),
            Span::styled(format!(" {name}"), Style::new().fg(t().subtle)),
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

// The newest images of the buffer, each under a row with the nick and the age.
fn draw_gallery(f: &mut Frame, app: &mut App, area: Rect) {
    let block = panel(title("images"));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let Some(b) = app.buffer() else { return };
    let mut items: Vec<(String, String, i64)> = Vec::new();
    for l in b.lines.iter().rev() {
        for r in l.urls.iter().rev() {
            let url = &l.message[r.clone()];
            if matches!(app.previews.get(url), Some(Preview::Image(_)))
                && !items.iter().any(|(u, _, _)| u == url)
            {
                items.push((url.to_string(), l.nick.clone().unwrap_or_default(), l.time));
            }
        }
    }
    if items.is_empty() {
        let p = Paragraph::new(Span::styled("no images", Style::new().fg(t().subtle)));
        f.render_widget(p, inner);
        return;
    }
    let now = Local::now().timestamp();
    let mut y = inner.y;
    for (url, nick, time) in items {
        let Some(Preview::Image(th)) = app.previews.get_mut(&url) else {
            continue;
        };
        let rows = th.rows as u16;
        if y + 1 + rows > inner.bottom() {
            break;
        }
        let caption = Line::from(vec![
            Span::styled(fit_left(&nick, 16), Style::new().fg(nick_color(&nick))),
            Span::styled(
                format!("  {}", age(now - time)),
                Style::new().fg(t().subtle),
            ),
        ]);
        f.render_widget(
            caption,
            Rect {
                y,
                height: 1,
                ..inner
            },
        );
        // The same cell size as in the chat, so the protocol is not resized again.
        let slot = Rect {
            x: inner.x,
            y: y + 1,
            width: inner.width.min(IMAGE_COLS),
            height: rows,
        };
        f.render_stateful_widget(StatefulImage::default(), slot, &mut th.proto);
        let hit = Rect {
            y,
            height: rows + 1,
            ..slot
        };
        app.hits.push((hit, Target::Url(url.clone())));
        app.spots.push((inner.x, y, Target::Url(url)));
        y += rows + 2;
    }
}

fn draw_buffers(f: &mut Frame, app: &App, area: Rect) {
    let block = panel(title("buffers"));
    let width = block.inner(area).width as usize;
    let mut selected = None;
    let items: Vec<ListItem> = app
        .shown()
        .enumerate()
        .map(|(i, b)| {
            if Some(b.full_name.as_str()) == app.current.as_deref() {
                selected = Some(i);
            }
            let indent = if matches!(b.kind.as_str(), "channel" | "private") {
                " "
            } else {
                ""
            };
            let (style, count) = if b.highlights > 0 {
                (
                    Style::new().fg(t().warning).bold(),
                    Span::styled(b.highlights.to_string(), Style::new().fg(t().warning)),
                )
            } else if b.unread > 0 {
                (
                    Style::new().fg(t().bright).bold(),
                    Span::styled(b.unread.to_string(), Style::new().fg(t().muted)),
                )
            } else if b.kind == "server" || b.kind.is_empty() {
                (Style::new().fg(t().subtle), Span::raw(""))
            } else {
                (Style::new().fg(t().muted), Span::raw(""))
            };
            let num = format!("{:>2} ", b.number);
            let room = width.saturating_sub(num.len() + indent.len() + count.width() + 1);
            let name = fit_left(b.name(), room);
            let pad = room.saturating_sub(name.width()) + 1;
            ListItem::new(Line::from(vec![
                Span::styled(num, Style::new().fg(t().subtle)),
                Span::raw(indent),
                Span::styled(name, style),
                Span::raw(" ".repeat(pad)),
                count,
            ]))
        })
        .collect();
    let list = List::new(items).block(block).highlight_style(
        Style::new()
            .bg(t().accent)
            .fg(t().bg)
            .add_modifier(Modifier::BOLD),
    );
    let mut state = ListState::default().with_selected(selected);
    f.render_stateful_widget(list, area, &mut state);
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
    let block = if app.compact {
        Block::new()
            .padding(Padding::horizontal(1))
            .style(Style::new().bg(t().bg).fg(t().fg))
    } else {
        panel(Line::from(vec![
            title(b.name()),
            Span::styled(format!("  {}", b.title), Style::new().fg(t().subtle)),
        ]))
    };
    let inner = block.inner(area);
    let ui = UiConfig {
        minimal: app.compact,
        ..app.ui.clone()
    };
    let chat = chat_rows(
        b,
        inner.width as usize,
        inner.height as usize,
        app.scroll,
        &ui,
        &app.previews,
    );
    f.render_widget(Paragraph::new(chat.rows).block(block), area);
    let x = (if app.compact {
        RAIL_W + 1
    } else if app.ui.timestamps {
        GUTTER
    } else {
        NICK_W + 1
    } + 2) as u16;
    for (row, url) in chat.slots {
        if let Some(Preview::Image(th)) = app.previews.get_mut(&url) {
            let slot = Rect {
                x: inner.x + x,
                y: inner.y + row as u16,
                width: inner.width.saturating_sub(x).min(IMAGE_COLS),
                height: th.rows as u16,
            };
            f.render_stateful_widget(StatefulImage::default(), slot, &mut th.proto);
            app.hits.push((slot, Target::Url(url.clone())));
            // The label goes on the bar before the image, so it does not cover the image.
            app.spots.push((slot.x - 2, slot.y, Target::Url(url)));
        }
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
    if chat.scroll > 0 {
        let mark = Line::from(Span::styled(
            format!(" +{} rows ", chat.scroll),
            Style::new().fg(t().warning).bg(t().overlay),
        ))
        .right_aligned();
        f.render_widget(mark, Rect { height: 1, ..area });
    }
    app.scroll = chat.scroll;
    app.chat_height = inner.height as usize;
    app.visible_urls = chat.urls;
}

pub struct Chat {
    pub rows: Vec<Line<'static>>,
    pub scroll: usize,
    // The first screen row and the URL of each image that is fully on the screen.
    pub slots: Vec<(usize, String)>,
    // The URLs of the lines that are on the screen.
    pub urls: Vec<String>,
    // The screen row and the cells of each part of a link.
    pub links: Vec<(usize, Link)>,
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
    image: Option<(String, usize)>,
    links: Vec<Link>,
}

impl Row {
    fn new(line: Line<'static>) -> Self {
        Self {
            line,
            ..Self::default()
        }
    }
}

pub fn chat_rows(
    b: &Buffer,
    width: usize,
    height: usize,
    scroll: usize,
    ui: &UiConfig,
    previews: &Cache,
) -> Chat {
    let mut rows: Vec<Row> = Vec::new();
    let mut spans: Vec<(usize, usize, &model::Line)> = Vec::new();
    let mut iter = b
        .lines
        .iter()
        .rev()
        .filter(|l| ui.joins_parts || l.kind != Kind::Event)
        .peekable();
    while let Some(l) = iter.next() {
        let start = rows.len();
        let (body, extra) = if ui.minimal {
            (
                rail_rows(l, iter.peek().copied(), width, ui.timestamps),
                rail_preview_rows(l, width, ui.timestamps, previews),
            )
        } else {
            (
                line_rows(l, width, ui.timestamps),
                preview_rows(l, width, ui.timestamps, previews),
            )
        };
        rows.extend(extra.into_iter().rev());
        rows.extend(body.into_iter().rev());
        spans.push((start, rows.len(), l));
        if rows.len() >= height + scroll {
            break;
        }
    }
    let scroll = scroll.min(rows.len().saturating_sub(height));
    let urls = spans
        .into_iter()
        .filter(|&(start, end, _)| start < scroll + height && end > scroll)
        .flat_map(|(_, _, l)| l.urls.iter().map(|r| l.message[r.clone()].to_string()))
        .collect();
    let mut out: Vec<Row> = rows.into_iter().skip(scroll).take(height).collect();
    out.reverse();
    let mut pad = vec![Row::default(); height.saturating_sub(out.len())];
    pad.append(&mut out);
    let mut slots = Vec::new();
    let mut lines = Vec::new();
    let mut links = Vec::new();
    for (i, row) in pad.into_iter().enumerate() {
        if let Some((url, n)) = row.image
            && i + n <= height
        {
            slots.push((i, url));
        }
        links.extend(row.links.into_iter().map(|l| (i, l)));
        lines.push(row.line);
    }
    Chat {
        rows: lines,
        scroll,
        slots,
        urls,
        links,
    }
}

// The spans of the line start with a prefix. The links get the width of the prefix.
fn text_row(mut spans: Vec<Span<'static>>, text: (Vec<Span<'static>>, Vec<Link>)) -> Row {
    let col: usize = spans.iter().map(|s| s.width()).sum();
    spans.extend(text.0);
    Row {
        line: Line::from(spans),
        image: None,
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

// The image slot is marked on its first row.
fn preview_rows(l: &model::Line, width: usize, timestamps: bool, previews: &Cache) -> Vec<Row> {
    let gutter = if timestamps { GUTTER } else { NICK_W + 1 };
    let w = width.saturating_sub(gutter + 2).max(8);
    let row = |s: Span<'static>| {
        Line::from(vec![
            Span::raw(" ".repeat(gutter)),
            Span::styled("| ", Style::new().fg(t().subtle)),
            s,
        ])
    };
    let mut out = Vec::new();
    for r in &l.urls {
        let url = &l.message[r.clone()];
        match previews.get(url) {
            Some(Preview::Card(c)) => {
                let site = Span::styled(fit_left(&c.site, w), Style::new().fg(t().muted));
                out.push(Row::new(row(site)));
                let title = Span::styled(fit_left(&c.title, w), Style::new().fg(t().fg).bold());
                out.push(Row::new(row(title)));
                if !c.text.is_empty() {
                    let text = Span::styled(fit_left(&c.text, w), Style::new().fg(t().subtle));
                    out.push(Row::new(row(text)));
                }
            }
            Some(Preview::Image(th)) => {
                out.push(Row {
                    image: Some((url.to_string(), th.rows)),
                    ..Row::new(row(Span::raw("")))
                });
                out.extend((1..th.rows).map(|_| Row::new(row(Span::raw("")))));
            }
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
        Kind::Msg if l.highlight => (
            Style::new().fg(t().bg).bg(t().warning).bold(),
            Style::new().fg(t().warning),
        ),
        Kind::Msg => (Style::new().fg(color), Style::new().fg(t().fg)),
        Kind::Action => (
            Style::new().fg(color).bold(),
            Style::new().fg(color).italic(),
        ),
        Kind::Event => {
            let c = match l.prefix.trim() {
                "-->" => t().success,
                "<--" => t().error,
                _ => t().subtle,
            };
            (Style::new().fg(c), Style::new().fg(t().subtle))
        }
        Kind::Other => (Style::new().fg(t().muted), Style::new().fg(t().muted)),
    }
}

fn line_rows(l: &model::Line, width: usize, timestamps: bool) -> Vec<Row> {
    let time = clock(l.time);
    let (cell_style, text_style) = styles(l, nick_color(&nick_of(l)));
    let cell = if l.kind == Kind::Action {
        "*"
    } else {
        l.prefix.as_str()
    };
    let gutter = if timestamps { GUTTER } else { NICK_W + 1 };
    let text_w = width.saturating_sub(gutter).max(10);
    let cell = fit_left(cell, NICK_W);
    let pad = " ".repeat(NICK_W - cell.width());
    wrap(&l.message, text_w)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let spans = if i == 0 {
                let mut v = Vec::new();
                if timestamps {
                    v.push(Span::styled(
                        format!("{time} "),
                        Style::new().fg(t().subtle),
                    ));
                }
                v.extend([
                    Span::raw(pad.clone()),
                    Span::styled(cell.clone(), cell_style),
                    Span::raw(" "),
                ]);
                v
            } else {
                vec![Span::raw(" ".repeat(gutter))]
            };
            text_row(spans, styled_range(&l.message, r, &l.urls, text_style))
        })
        .collect()
}

// Minimal mode: the nick once per run, a rail in its color, the time at the right edge.
fn rail_rows(
    l: &model::Line,
    older: Option<&model::Line>,
    width: usize,
    timestamps: bool,
) -> Vec<Row> {
    let nick = nick_of(l);
    let (cell_style, text_style) = styles(l, nick_color(&nick));
    let cont = l.kind == Kind::Msg
        && !l.highlight
        && l.nick.is_some()
        && older.is_some_and(|o| o.kind == Kind::Msg && o.nick == l.nick);
    let mark = if l.highlight {
        t().warning
    } else {
        cell_style.fg.unwrap_or(t().subtle)
    };
    let cell = match l.kind {
        Kind::Msg | Kind::Action => nick.as_str(),
        _ => l.prefix.as_str(),
    };
    let cell = fit_left(cell, RAIL_W);
    let text_w = width
        .saturating_sub(RAIL_W + 1 + time_w(timestamps))
        .max(10);
    wrap(&l.message, text_w)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let spans = if i == 0 && !cont {
                vec![
                    Span::styled(cell.clone(), cell_style.bold()),
                    Span::raw(" ".repeat(RAIL_W - cell.width())),
                    Span::styled(RAIL, Style::new().fg(mark)),
                ]
            } else {
                vec![
                    Span::raw(" ".repeat(RAIL_W)),
                    Span::styled(RAIL, Style::new().fg(t().overlay)),
                ]
            };
            let mut row = text_row(spans, styled_range(&l.message, r, &l.urls, text_style));
            if i == 0 && timestamps {
                let used = row.line.width();
                row.line
                    .push_span(Span::raw(" ".repeat(width.saturating_sub(used + 5))));
                row.line
                    .push_span(Span::styled(clock(l.time), Style::new().fg(t().subtle)));
            }
            row
        })
        .collect()
}

fn rail_preview_rows(
    l: &model::Line,
    width: usize,
    timestamps: bool,
    previews: &Cache,
) -> Vec<Row> {
    let w = width.saturating_sub(RAIL_W + 3 + time_w(timestamps)).max(8);
    let row = |spans: Vec<Span<'static>>| {
        let mut v = vec![
            Span::raw(" ".repeat(RAIL_W)),
            Span::styled(RAIL, Style::new().fg(t().overlay)),
            Span::raw("  "),
        ];
        v.extend(spans);
        Line::from(v)
    };
    let mut out = Vec::new();
    for r in &l.urls {
        let url = &l.message[r.clone()];
        match previews.get(url) {
            Some(Preview::Card(c)) => {
                let site = fit_left(&c.site, w);
                let title = fit_left(&c.title, w.saturating_sub(site.width() + 2));
                out.push(Row::new(row(vec![
                    Span::styled(site, Style::new().fg(t().accent2)),
                    Span::raw("  "),
                    Span::styled(title, Style::new().fg(t().fg).bold()),
                ])));
                if !c.text.is_empty() {
                    let text = Span::styled(fit_left(&c.text, w), Style::new().fg(t().muted));
                    out.push(Row::new(row(vec![text])));
                }
            }
            Some(Preview::Image(th)) => {
                out.push(Row {
                    image: Some((url.to_string(), th.rows)),
                    ..Row::new(row(vec![]))
                });
                out.extend((1..th.rows).map(|_| Row::new(row(vec![]))));
            }
            _ => {}
        }
    }
    out
}

// The time is 5 cells with at least 3 cells of space before it.
fn time_w(timestamps: bool) -> usize {
    if timestamps { 8 } else { 0 }
}

fn styled_range(
    s: &str,
    row: Range<usize>,
    urls: &[Range<usize>],
    base: Style,
) -> (Vec<Span<'static>>, Vec<Link>) {
    let link = Style::new()
        .fg(t().accent)
        .add_modifier(Modifier::UNDERLINED);
    let mut out = Vec::new();
    let mut links = Vec::new();
    let mut at = row.start;
    let mut col = 0;
    for u in urls {
        let (a, b) = (u.start.max(row.start), u.end.min(row.end));
        if a >= b {
            continue;
        }
        if at < a {
            col += s[at..a].width();
            out.push(Span::styled(s[at..a].to_string(), base));
        }
        let width = s[a..b].width();
        links.push(Link {
            col,
            width,
            url: s[u.clone()].to_string(),
            start: a == u.start,
        });
        col += width;
        out.push(Span::styled(s[a..b].to_string(), link));
        at = b;
    }
    if at < row.end {
        out.push(Span::styled(s[at..row.end].to_string(), base));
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

// Returns the area of the nick rows, for clicks.
fn draw_nicks(f: &mut Frame, b: &Buffer, filter: Option<&str>, area: Rect) -> Rect {
    let block = panel(Line::from(vec![
        title("nicks"),
        Span::styled(format!(" {}", b.nicks.len()), Style::new().fg(t().subtle)),
    ]));
    let inner = block.inner(area);
    let width = inner.width as usize;
    let rows: Vec<Line> = b
        .nicks
        .iter()
        .map(|n| {
            let pc = match n.prefix.as_str() {
                "~" | "&" => t().error,
                "@" => t().success,
                "%" => t().accent,
                "+" => t().warning,
                _ => t().subtle,
            };
            let line = Line::from(vec![
                Span::styled(format!("{:1}", n.prefix), Style::new().fg(pc).bold()),
                Span::styled(
                    fit_left(&n.name, width.saturating_sub(1)),
                    Style::new().fg(nick_color(&n.name)),
                ),
            ]);
            if filter.is_some_and(|f| f.eq_ignore_ascii_case(&n.name)) {
                line.style(Style::new().bg(t().overlay).bold())
            } else {
                line
            }
        })
        .collect();
    f.render_widget(Paragraph::new(rows).block(block), area);
    inner
}

fn draw_links(f: &mut Frame, b: &Buffer, filter: Option<&str>, area: Rect) {
    let block = panel(match filter {
        Some(n) => Line::from(vec![
            title("links of"),
            Span::styled(format!(" {n}"), Style::new().fg(nick_color(n)).bold()),
            Span::styled("  Esc all", Style::new().fg(t().subtle)),
        ]),
        None => Line::from(title("links")),
    });
    let inner = block.inner(area);
    let width = inner.width as usize;
    let now = Local::now().timestamp();
    let mut rows = Vec::new();
    let lines = b.lines.iter().rev().filter(|l| {
        filter.is_none_or(|f| l.nick.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(f)))
    });
    'outer: for l in lines {
        for r in l.urls.iter().rev() {
            if rows.len() + 2 > inner.height as usize {
                break 'outer;
            }
            let url = &l.message[r.clone()];
            let shown = url.split_once("://").map_or(url, |(_, rest)| rest);
            rows.push(Line::from(Span::styled(
                fit_left(shown, width),
                Style::new().fg(t().accent),
            )));
            let who = l.nick.clone().unwrap_or_default();
            rows.push(Line::from(vec![
                Span::styled(who.clone(), Style::new().fg(nick_color(&who))),
                Span::styled(
                    format!("  {}", age(now - l.time)),
                    Style::new().fg(t().subtle),
                ),
            ]));
        }
    }
    if rows.is_empty() && filter.is_some() {
        rows.push(Line::from(Span::styled(
            "no links",
            Style::new().fg(t().subtle),
        )));
    }
    f.render_widget(Paragraph::new(rows).block(block), area);
}

pub fn age(secs: i64) -> String {
    match secs.max(0) {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}

fn draw_input(f: &mut Frame, app: &App, area: Rect) {
    let (prompt, sep) = match app.buffer() {
        Some(b) if app.compact => (format!("{} ", b.name()), RAIL),
        _ => ("> ".to_string(), ""),
    };
    let prompt_color = match app.conn {
        Conn::Up(_) => t().accent,
        Conn::Connecting => t().warning,
        Conn::Down(_) => t().error,
    };
    let prompt_w = prompt.width() + sep.width();
    let avail = (area.width as usize).saturating_sub(prompt_w + 2);
    let before: Vec<char> = app.input.chars().take(app.cursor).collect();
    let mut skip = 0;
    while before[skip..]
        .iter()
        .map(|c| c.width().unwrap_or(0))
        .sum::<usize>()
        > avail
    {
        skip += 1;
    }
    let shown: String = app.input.chars().skip(skip).collect();
    let body = if app.input.is_empty() && !app.compact {
        let target = app.buffer().map_or("", |b| b.name());
        Span::styled(format!("message {target}"), Style::new().fg(t().subtle))
    } else {
        Span::styled(shown, Style::new().fg(t().fg))
    };
    let line = Line::from(vec![
        Span::styled(prompt, Style::new().fg(prompt_color).bold()),
        Span::styled(sep, Style::new().fg(t().subtle)),
        body,
    ]);
    f.render_widget(
        Paragraph::new(line)
            .style(Style::new().bg(t().overlay))
            .block(Block::new().padding(Padding::horizontal(1))),
        area,
    );
    let cx: usize = before[skip..].iter().map(|c| c.width().unwrap_or(0)).sum();
    f.set_cursor_position((area.x + 1 + prompt_w as u16 + cx as u16, area.y));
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
            Span::styled("[ ] ", Style::new().fg(t().subtle))
        }
    };
    let mut items = vec![section("display")];
    for (i, (label, key)) in TOGGLES.iter().enumerate() {
        items.push(ListItem::new(Line::from(vec![
            Span::raw(" "),
            check(app.toggle_value(i)),
            Span::styled(format!("{label:<32}"), Style::new().fg(t().fg)),
            Span::styled(*key, Style::new().fg(t().subtle)),
        ])));
    }
    items.push(ListItem::new(""));
    items.push(section("buffers"));
    for b in app.settings_buffers() {
        let shown = !app.ui.hidden_buffers.contains(&b.full_name);
        items.push(ListItem::new(Line::from(vec![
            Span::raw(" "),
            check(shown),
            Span::styled(format!("{:>2} ", b.number), Style::new().fg(t().subtle)),
            Span::styled(format!("{:<25}", b.name()), Style::new().fg(t().fg)),
            Span::styled(b.full_name.clone(), Style::new().fg(t().subtle)),
        ])));
    }
    let cursor = app.settings.unwrap_or(0);
    let selected = if cursor < TOGGLES.len() {
        cursor + 1
    } else {
        cursor + 3
    };
    let mut block = panel(title("settings"));
    if let Some(n) = &app.notice {
        block = block.title_bottom(Line::from(Span::styled(
            format!(" {n} "),
            Style::new().fg(t().subtle),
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
    } else {
        &[
            ("C-n/C-p", "buffer"),
            ("M-a", "activity"),
            ("C-o", "hints"),
            ("M-u", "nick links"),
            ("F2", "side"),
            ("F5", "dash"),
            ("F10", "menu"),
            ("F1", "help"),
            ("C-c", "quit"),
        ]
    };
    let mut spans = Vec::new();
    for (k, label) in keys {
        spans.push(Span::styled(*k, Style::new().fg(t().accent).bold()));
        spans.push(Span::styled(
            format!(" {label}   "),
            Style::new().fg(t().subtle),
        ));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
    if let Conn::Up(v) = &app.conn {
        let v = Line::from(Span::styled(
            format!("weechat {v}"),
            Style::new().fg(t().subtle),
        ))
        .right_aligned();
        f.render_widget(Paragraph::new(v), area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn adds_preview_rows() {
        use crate::preview::{Card, tests};
        let b = tests::buffer(&["see http://h/a", "http://h/i.png"]);
        let mut cache = Cache::default();
        let card = Card {
            site: "h".into(),
            title: "A page".into(),
            text: "About it".into(),
        };
        cache.insert("http://h/a".into(), Preview::Card(card));
        cache.insert("http://h/i.png".into(), tests::image());
        let text = |l: &Line| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        };
        let chat = chat_rows(&b, 80, 20, 0, &UiConfig::default(), &cache);
        let rows = chat.rows;
        assert_eq!(rows.len(), 20);
        assert!(text(&rows[10]).ends_with("| h"));
        assert!(text(&rows[11]).ends_with("| A page"));
        assert!(text(&rows[12]).ends_with("| About it"));
        assert!(text(&rows[13]).contains("http://h/i.png"));
        assert_eq!(chat.slots, vec![(14, "http://h/i.png".to_string())]);
        assert_eq!(chat.urls, vec!["http://h/i.png", "http://h/a"]);
        let chat = chat_rows(&b, 80, 8, 0, &UiConfig::default(), &cache);
        assert_eq!(chat.slots, vec![(2, "http://h/i.png".to_string())]);
        let chat = chat_rows(&b, 80, 8, 1, &UiConfig::default(), &cache);
        assert!(chat.slots.is_empty());
        let chat = chat_rows(&b, 80, 3, 0, &UiConfig::default(), &cache);
        assert_eq!(chat.urls, vec!["http://h/i.png"]);
    }

    #[test]
    fn draws_nick_rail() {
        use crate::preview::{Card, tests};
        let mut b = tests::buffer(&["hi", "see http://h/a", "yo"]);
        for (l, n) in b.lines.iter_mut().zip(["ann", "ann", "bob"]) {
            l.nick = Some(n.into());
        }
        let mut cache = Cache::default();
        let card = Card {
            site: "h".into(),
            title: "A page".into(),
            text: "About it".into(),
        };
        cache.insert("http://h/a".into(), Preview::Card(card));
        let text = |l: &Line| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        };
        let ui = UiConfig {
            minimal: true,
            ..UiConfig::default()
        };
        let rows: Vec<String> = chat_rows(&b, 60, 5, 0, &ui, &cache)
            .rows
            .iter()
            .map(text)
            .collect();
        assert!(rows[0].starts_with("ann        ▏hi "));
        assert!(rows[1].starts_with("           ▏see http://h/a "));
        assert_eq!(rows[2], "           ▏  h  A page");
        assert_eq!(rows[3], "           ▏  About it");
        assert!(rows[4].starts_with("bob        ▏yo "));
        for r in [&rows[0], &rows[1], &rows[4]] {
            assert_eq!(r.width(), 60);
        }
        let ui = UiConfig {
            timestamps: false,
            ..ui
        };
        let chat = chat_rows(&b, 60, 5, 0, &ui, &cache);
        assert_eq!(text(&chat.rows[4]), "bob        ▏yo");
    }

    #[test]
    fn finds_link_cells() {
        use crate::preview::tests;
        let b = tests::buffer(&["see http://h/abcdefgh ok"]);
        let ui = UiConfig {
            timestamps: false,
            ..UiConfig::default()
        };
        let chat = chat_rows(&b, NICK_W + 1 + 16, 3, 0, &ui, &Cache::default());
        let url = "http://h/abcdefgh".to_string();
        let link = |col, width, start| Link {
            col,
            width,
            url: url.clone(),
            start,
        };
        assert_eq!(
            chat.links,
            vec![
                (1, link(NICK_W + 1, 16, true)),
                (2, link(NICK_W + 1, 1, false)),
            ]
        );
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
