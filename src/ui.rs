use std::collections::HashSet;
use std::ops::Range;

use chrono::{Local, TimeZone};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Padding, Paragraph, Sparkline};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{App, Conn};
use crate::model::{self, Buffer, Kind};

// Grafana dark theme tokens, see grafana/packages/grafana-data/src/themes/createColors.ts
const CANVAS: Color = Color::Rgb(0x11, 0x12, 0x17);
const PANEL: Color = Color::Rgb(0x18, 0x1b, 0x1f);
const TEXT: Color = Color::Rgb(0xcc, 0xcc, 0xdc);
const DIM: Color = Color::Rgb(0x8d, 0x8d, 0x9a);
const FAINT: Color = Color::Rgb(0x5c, 0x5f, 0x68);
const BLUE: Color = Color::Rgb(0x6e, 0x9f, 0xff);
const GREEN: Color = Color::Rgb(0x73, 0xbf, 0x69);
const YELLOW: Color = Color::Rgb(0xf2, 0xcc, 0x0c);
const ORANGE: Color = Color::Rgb(0xff, 0x98, 0x30);
const RED: Color = Color::Rgb(0xf2, 0x49, 0x5c);
const PURPLE: Color = Color::Rgb(0xb8, 0x77, 0xd9);

// Same nick palette as the mombot word cloud (mombot grafana/common.py).
const NICK_COLORS: [Color; 10] = [
    Color::Rgb(0x73, 0xbf, 0x69),
    Color::Rgb(0xf2, 0xcc, 0x0c),
    Color::Rgb(0x8a, 0xb8, 0xff),
    Color::Rgb(0xff, 0x78, 0x0a),
    Color::Rgb(0xf2, 0x49, 0x5c),
    Color::Rgb(0x57, 0x94, 0xf2),
    Color::Rgb(0xb8, 0x77, 0xd9),
    Color::Rgb(0xfa, 0xde, 0x2a),
    Color::Rgb(0x56, 0xa6, 0x4b),
    Color::Rgb(0xff, 0x98, 0x30),
];

const NICK_W: usize = 12;
const GUTTER: usize = 5 + 1 + NICK_W + 1;

pub fn nick_color(nick: &str) -> Color {
    let h = nick.to_lowercase().bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    NICK_COLORS[h as usize % NICK_COLORS.len()]
}

fn panel<'a>(title: impl Into<Line<'a>>) -> Block<'a> {
    Block::new()
        .title(title)
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(PANEL).fg(TEXT))
}

fn title(s: &str) -> Span<'static> {
    Span::styled(format!(" {s}"), Style::new().fg(TEXT).bold())
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    f.render_widget(Block::new().style(Style::new().bg(CANVAS)), area);
    let area = Rect { x: area.x + 1, width: area.width.saturating_sub(2), ..area };
    let stats_h = if area.height >= 24 { 3 } else { 0 };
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
    if stats_h > 0 && let Some(b) = app.buffer() {
        draw_stats(f, b, stats);
    }

    let side = app.show_side && body.width >= 110;
    let [list, chat, right] = Layout::horizontal([
        Constraint::Length(24),
        Constraint::Fill(1),
        Constraint::Length(if side { 34 } else { 0 }),
    ])
    .spacing(1)
    .areas(body);
    draw_buffers(f, app, list);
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
        Span::styled("tjattui", Style::new().fg(BLUE).bold()),
        Span::styled("  /  ", Style::new().fg(FAINT)),
        Span::styled(name.to_string(), Style::new().fg(TEXT)),
    ]);
    let (dot, label) = match &app.conn {
        Conn::Connecting => (YELLOW, "connecting".to_string()),
        Conn::Up(_) => (GREEN, "connected".to_string()),
        Conn::Down(r) => (RED, format!("down: {r}")),
    };
    let right = Line::from(vec![
        Span::styled(" ", Style::new().bg(dot)),
        Span::styled(format!(" {label}   "), Style::new().fg(DIM)),
        Span::styled(Local::now().format("%H:%M").to_string(), Style::new().fg(TEXT).bold()),
    ])
    .right_aligned();
    let right_w = right.width() as u16;
    let [l, r] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_w.min(area.width / 2 + 20))])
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
    let hour: Vec<&model::Line> = b.lines.iter().filter(talk).filter(|l| l.time >= now - 3600).collect();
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
        ("nicks", b.nicks.len(), BLUE),
        ("msgs 1h", s.msgs, GREEN),
        ("active 1h", s.active, YELLOW),
        ("links", s.links, PURPLE),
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
        let p = Paragraph::new(Span::styled(value.to_string(), Style::new().fg(color).bold()))
            .block(panel(title(name)));
        f.render_widget(p, areas[i]);
    }
    let block = panel(title("messages / 5m, last 3h"));
    let inner = block.inner(areas[4]);
    f.render_widget(block, areas[4]);
    let width = inner.width as usize;
    let data: Vec<u64> = s.rate[s.rate.len().saturating_sub(width)..].to_vec();
    f.render_widget(Sparkline::default().data(data).style(Style::new().fg(GREEN)), inner);
}

fn draw_buffers(f: &mut Frame, app: &App, area: Rect) {
    let block = panel(title("buffers"));
    let width = block.inner(area).width as usize;
    let mut selected = None;
    let items: Vec<ListItem> = app
        .state
        .visible()
        .enumerate()
        .map(|(i, b)| {
            if Some(b.full_name.as_str()) == app.current.as_deref() {
                selected = Some(i);
            }
            let indent = if matches!(b.kind.as_str(), "channel" | "private") { " " } else { "" };
            let (style, count) = if b.highlights > 0 {
                (Style::new().fg(ORANGE).bold(), Span::styled(b.highlights.to_string(), Style::new().fg(ORANGE)))
            } else if b.unread > 0 {
                (Style::new().fg(TEXT).bold(), Span::styled(b.unread.to_string(), Style::new().fg(DIM)))
            } else if b.kind == "server" || b.kind.is_empty() {
                (Style::new().fg(FAINT), Span::raw(""))
            } else {
                (Style::new().fg(DIM), Span::raw(""))
            };
            let num = format!("{:>2} ", b.number);
            let room = width.saturating_sub(num.len() + indent.len() + count.width() + 1);
            let name = fit_left(b.name(), room);
            let pad = room.saturating_sub(name.width()) + 1;
            ListItem::new(Line::from(vec![
                Span::styled(num, Style::new().fg(FAINT)),
                Span::raw(indent),
                Span::styled(name, style),
                Span::raw(" ".repeat(pad)),
                count,
            ]))
        })
        .collect();
    let list = List::new(items)
        .block(block)
        .highlight_style(Style::new().bg(BLUE).fg(CANVAS).add_modifier(Modifier::BOLD));
    let mut state = ListState::default().with_selected(selected);
    f.render_stateful_widget(list, area, &mut state);
}

fn draw_chat(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(b) = app.buffer() else {
        f.render_widget(panel(title("chat")), area);
        return;
    };
    let mut block = panel(Line::from(vec![
        title(b.name()),
        Span::styled(format!("  {}", b.title), Style::new().fg(FAINT)),
    ]));
    let inner = block.inner(area);
    let (rows, scroll) = chat_rows(b, inner.width as usize, inner.height as usize, app.scroll);
    if scroll > 0 {
        block = block.title_top(
            Line::from(Span::styled(format!(" +{scroll} rows "), Style::new().fg(CANVAS).bg(ORANGE))).right_aligned(),
        );
    }
    f.render_widget(Paragraph::new(rows).block(block), area);
    app.scroll = scroll;
    app.chat_height = inner.height as usize;
}

pub fn chat_rows(b: &Buffer, width: usize, height: usize, scroll: usize) -> (Vec<Line<'static>>, usize) {
    let mut rows: Vec<Line> = Vec::new();
    for l in b.lines.iter().rev() {
        rows.extend(line_rows(l, width).into_iter().rev());
        if rows.len() >= height + scroll {
            break;
        }
    }
    let scroll = scroll.min(rows.len().saturating_sub(height));
    let mut out: Vec<Line> = rows.into_iter().skip(scroll).take(height).collect();
    out.reverse();
    let mut pad = vec![Line::default(); height.saturating_sub(out.len())];
    pad.append(&mut out);
    (pad, scroll)
}

fn line_rows(l: &model::Line, width: usize) -> Vec<Line<'static>> {
    let time = Local
        .timestamp_opt(l.time, 0)
        .single()
        .map_or_else(|| "--:--".to_string(), |t| t.format("%H:%M").to_string());
    let nick = l.nick.clone().unwrap_or_else(|| l.prefix.trim_start_matches(['~', '&', '@', '%', '+']).to_string());
    let color = nick_color(&nick);
    let (cell, cell_style, text_style) = match l.kind {
        Kind::Msg if l.highlight => (l.prefix.as_str(), Style::new().fg(CANVAS).bg(ORANGE).bold(), Style::new().fg(ORANGE)),
        Kind::Msg => (l.prefix.as_str(), Style::new().fg(color), Style::new().fg(TEXT)),
        Kind::Action => ("*", Style::new().fg(color).bold(), Style::new().fg(color).italic()),
        Kind::Event => {
            let c = match l.prefix.trim() {
                "-->" => GREEN,
                "<--" => RED,
                _ => FAINT,
            };
            (l.prefix.as_str(), Style::new().fg(c), Style::new().fg(FAINT))
        }
        Kind::Other => (l.prefix.as_str(), Style::new().fg(DIM), Style::new().fg(DIM)),
    };
    let text_w = width.saturating_sub(GUTTER).max(10);
    let cell = fit_left(cell, NICK_W);
    let pad = " ".repeat(NICK_W - cell.width());
    wrap(&l.message, text_w)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let mut spans = if i == 0 {
                vec![
                    Span::styled(format!("{time} "), Style::new().fg(FAINT)),
                    Span::raw(pad.clone()),
                    Span::styled(cell.clone(), cell_style),
                    Span::raw(" "),
                ]
            } else {
                vec![Span::raw(" ".repeat(GUTTER))]
            };
            spans.extend(styled_range(&l.message, r, &l.urls, text_style));
            Line::from(spans)
        })
        .collect()
}

fn styled_range(s: &str, row: Range<usize>, urls: &[Range<usize>], base: Style) -> Vec<Span<'static>> {
    let link = Style::new().fg(BLUE).add_modifier(Modifier::UNDERLINED);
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
        Span::styled(format!(" {}", b.nicks.len()), Style::new().fg(FAINT)),
    ]));
    let width = block.inner(area).width as usize;
    let rows: Vec<Line> = b
        .nicks
        .iter()
        .map(|n| {
            let pc = match n.prefix.as_str() {
                "~" | "&" => RED,
                "@" => GREEN,
                "%" => BLUE,
                "+" => YELLOW,
                _ => FAINT,
            };
            Line::from(vec![
                Span::styled(format!("{:1}", n.prefix), Style::new().fg(pc).bold()),
                Span::styled(fit_left(&n.name, width.saturating_sub(1)), Style::new().fg(nick_color(&n.name))),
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
            rows.push(Line::from(Span::styled(fit_left(shown, width), Style::new().fg(BLUE))));
            let who = l.nick.clone().unwrap_or_default();
            rows.push(Line::from(vec![
                Span::styled(who.clone(), Style::new().fg(nick_color(&who))),
                Span::styled(format!("  {}", age(now - l.time)), Style::new().fg(FAINT)),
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
    let prompt = "> ";
    let avail = (area.width as usize).saturating_sub(prompt.len() + 2);
    let before: Vec<char> = app.input.chars().take(app.cursor).collect();
    let mut skip = 0;
    while before[skip..].iter().map(|c| c.width().unwrap_or(0)).sum::<usize>() > avail {
        skip += 1;
    }
    let shown: String = app.input.chars().skip(skip).collect();
    let body = if app.input.is_empty() {
        let target = app.buffer().map_or("", |b| b.name());
        Span::styled(format!("message {target}"), Style::new().fg(FAINT))
    } else {
        Span::styled(shown, Style::new().fg(TEXT))
    };
    let line = Line::from(vec![Span::styled(prompt, Style::new().fg(BLUE).bold()), body]);
    f.render_widget(Paragraph::new(line).style(Style::new().bg(PANEL)).block(Block::new().padding(Padding::horizontal(1))), area);
    let cx: usize = before[skip..].iter().map(|c| c.width().unwrap_or(0)).sum();
    f.set_cursor_position((area.x + 1 + prompt.len() as u16 + cx as u16, area.y));
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let keys = [
        ("C-n/C-p", "buffer"),
        ("M-1..0", "jump"),
        ("M-a", "activity"),
        ("PgUp/PgDn", "scroll"),
        ("Tab", "nick"),
        ("C-o", "open link"),
        ("F2", "panels"),
        ("C-c", "quit"),
    ];
    let mut spans = Vec::new();
    for (k, label) in keys {
        spans.push(Span::styled(k, Style::new().fg(BLUE).bold()));
        spans.push(Span::styled(format!(" {label}   "), Style::new().fg(FAINT)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
    if let Conn::Up(v) = &app.conn {
        let v = Line::from(Span::styled(format!("weechat {v}"), Style::new().fg(FAINT))).right_aligned();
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
    fn ages() {
        assert_eq!(age(5), "5s");
        assert_eq!(age(125), "2m");
        assert_eq!(age(7200), "2h");
        assert_eq!(age(200000), "2d");
    }
}
