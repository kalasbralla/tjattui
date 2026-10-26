use std::collections::HashSet;
use std::ops::Range;

use chrono::{Local, TimeZone};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Padding, Paragraph, Sparkline};
use ratatui_image::StatefulImage;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{App, Conn, TOGGLES};
use crate::config::UiConfig;
use crate::model::{self, Buffer, Kind};
use crate::preview::{Cache, IMAGE_COLS, Preview};
use crate::theme::{self, Theme};

const NICK_W: usize = 12;
const GUTTER: usize = 5 + 1 + NICK_W + 1;
const RAIL_W: usize = 11;
const RAIL: &str = "▏";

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
    let area = f.area();
    if app.ui.minimal && app.settings.is_none() {
        f.render_widget(Block::new().style(Style::new().bg(t().bg)), area);
        let [chat, input] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
        draw_chat(f, app, chat);
        draw_input(f, app, input);
        return;
    }
    f.render_widget(Block::new().style(Style::new().bg(t().surface)), area);
    let area = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };
    let stats_h = if app.ui.stats && app.settings.is_none() && area.height >= 24 {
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

    let side = app.ui.side_panels && body.width >= 110;
    let [list, chat, right] = Layout::horizontal([
        Constraint::Length(if app.ui.buffer_list { 24 } else { 0 }),
        Constraint::Fill(1),
        Constraint::Length(if side { 34 } else { 0 }),
    ])
    .spacing(1)
    .areas(body);
    if app.ui.buffer_list {
        draw_buffers(f, app, list);
    }
    draw_chat(f, app, chat);
    if side && let Some(b) = app.buffer() {
        let [nicks, links] = Layout::vertical([Constraint::Percentage(45), Constraint::Fill(1)])
            .spacing(1)
            .areas(right);
        draw_nicks(f, b, nicks);
        draw_links(f, b, links);
    }
    draw_input(f, app, input);
    draw_footer(f, app, footer);
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let name = app.buffer().map_or("", |b| b.full_name.as_str());
    let left = Line::from(vec![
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
    let block = if app.ui.minimal {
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
    let chat = chat_rows(
        b,
        inner.width as usize,
        inner.height as usize,
        app.scroll,
        &app.ui,
        &app.previews,
    );
    f.render_widget(Paragraph::new(chat.rows).block(block), area);
    let x = (if app.ui.minimal {
        RAIL_W + 1
    } else if app.ui.timestamps {
        GUTTER
    } else {
        NICK_W + 1
    } + 2) as u16;
    for (row, url) in chat.slots {
        if let Some(Preview::Image(p, n)) = app.previews.get_mut(&url) {
            let slot = Rect {
                x: inner.x + x,
                y: inner.y + row as u16,
                width: inner.width.saturating_sub(x).min(IMAGE_COLS),
                height: *n as u16,
            };
            f.render_stateful_widget(StatefulImage::default(), slot, p.as_mut());
        }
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
}

pub fn chat_rows(
    b: &Buffer,
    width: usize,
    height: usize,
    scroll: usize,
    ui: &UiConfig,
    previews: &Cache,
) -> Chat {
    let mut rows: Vec<(Line, Option<(String, usize)>)> = Vec::new();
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
        rows.extend(body.into_iter().map(|r| (r, None)).rev());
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
    let mut out: Vec<(Line, Option<(String, usize)>)> =
        rows.into_iter().skip(scroll).take(height).collect();
    out.reverse();
    let mut pad = vec![(Line::default(), None); height.saturating_sub(out.len())];
    pad.append(&mut out);
    let mut slots = Vec::new();
    let mut lines = Vec::new();
    for (i, (line, image)) in pad.into_iter().enumerate() {
        if let Some((url, n)) = image
            && i + n <= height
        {
            slots.push((i, url));
        }
        lines.push(line);
    }
    Chat {
        rows: lines,
        scroll,
        slots,
        urls,
    }
}

// The image slot is marked on its first row.
fn preview_rows(
    l: &model::Line,
    width: usize,
    timestamps: bool,
    previews: &Cache,
) -> Vec<(Line<'static>, Option<(String, usize)>)> {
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
                out.push((row(site), None));
                let title = Span::styled(fit_left(&c.title, w), Style::new().fg(t().fg).bold());
                out.push((row(title), None));
                if !c.text.is_empty() {
                    let text = Span::styled(fit_left(&c.text, w), Style::new().fg(t().subtle));
                    out.push((row(text), None));
                }
            }
            Some(Preview::Image(_, n)) => {
                out.push((row(Span::raw("")), Some((url.to_string(), *n))));
                out.extend((1..*n).map(|_| (row(Span::raw("")), None)));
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

fn line_rows(l: &model::Line, width: usize, timestamps: bool) -> Vec<Line<'static>> {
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
            let mut spans = if i == 0 {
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
            spans.extend(styled_range(&l.message, r, &l.urls, text_style));
            Line::from(spans)
        })
        .collect()
}

// Minimal mode: the nick once per run, a rail in its color, the time at the right edge.
fn rail_rows(
    l: &model::Line,
    older: Option<&model::Line>,
    width: usize,
    timestamps: bool,
) -> Vec<Line<'static>> {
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
            let mut spans = if i == 0 && !cont {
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
            spans.extend(styled_range(&l.message, r, &l.urls, text_style));
            if i == 0 && timestamps {
                let used: usize = spans.iter().map(|s| s.width()).sum();
                spans.push(Span::raw(" ".repeat(width.saturating_sub(used + 5))));
                spans.push(Span::styled(clock(l.time), Style::new().fg(t().subtle)));
            }
            Line::from(spans)
        })
        .collect()
}

fn rail_preview_rows(
    l: &model::Line,
    width: usize,
    timestamps: bool,
    previews: &Cache,
) -> Vec<(Line<'static>, Option<(String, usize)>)> {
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
                out.push((
                    row(vec![
                        Span::styled(site, Style::new().fg(t().accent2)),
                        Span::raw("  "),
                        Span::styled(title, Style::new().fg(t().fg).bold()),
                    ]),
                    None,
                ));
                if !c.text.is_empty() {
                    let text = Span::styled(fit_left(&c.text, w), Style::new().fg(t().muted));
                    out.push((row(vec![text]), None));
                }
            }
            Some(Preview::Image(_, n)) => {
                out.push((row(vec![]), Some((url.to_string(), *n))));
                out.extend((1..*n).map(|_| (row(vec![]), None)));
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
) -> Vec<Span<'static>> {
    let link = Style::new()
        .fg(t().accent)
        .add_modifier(Modifier::UNDERLINED);
    let mut out = Vec::new();
    let mut at = row.start;
    for u in urls {
        let (a, b) = (u.start.max(row.start), u.end.min(row.end));
        if a >= b {
            continue;
        }
        if at < a {
            out.push(Span::styled(s[at..a].to_string(), base));
        }
        out.push(Span::styled(s[a..b].to_string(), link));
        at = b;
    }
    if at < row.end {
        out.push(Span::styled(s[at..row.end].to_string(), base));
    }
    out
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

fn draw_nicks(f: &mut Frame, b: &Buffer, area: Rect) {
    let block = panel(Line::from(vec![
        title("nicks"),
        Span::styled(format!(" {}", b.nicks.len()), Style::new().fg(t().subtle)),
    ]));
    let width = block.inner(area).width as usize;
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
            Line::from(vec![
                Span::styled(format!("{:1}", n.prefix), Style::new().fg(pc).bold()),
                Span::styled(
                    fit_left(&n.name, width.saturating_sub(1)),
                    Style::new().fg(nick_color(&n.name)),
                ),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(rows).block(block), area);
}

fn draw_links(f: &mut Frame, b: &Buffer, area: Rect) {
    let block = panel(title("links"));
    let inner = block.inner(area);
    let width = inner.width as usize;
    let now = Local::now().timestamp();
    let mut rows = Vec::new();
    'outer: for l in b.lines.iter().rev() {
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
        Some(b) if app.ui.minimal => (format!("{} ", b.name()), RAIL),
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
    let body = if app.input.is_empty() && !app.ui.minimal {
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
    f.render_stateful_widget(list, area, &mut state);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let keys: &[(&str, &str)] = if app.settings.is_some() {
        &[
            ("Up/Down", "move"),
            ("Space", "toggle"),
            ("Esc", "close"),
            ("C-c", "quit"),
        ]
    } else {
        &[
            ("C-n/C-p", "buffer"),
            ("M-1..0", "jump"),
            ("M-a", "activity"),
            ("M-h", "hide buffer"),
            ("PgUp/PgDn", "scroll"),
            ("Tab", "nick"),
            ("C-o", "open link"),
            ("F1", "settings"),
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
    fn ages() {
        assert_eq!(age(5), "5s");
        assert_eq!(age(125), "2m");
        assert_eq!(age(7200), "2h");
        assert_eq!(age(200000), "2d");
    }
}
