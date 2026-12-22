use super::*;
use crate::daily::Day;
use crate::profile::Facts;

// The page of a nick, as the profile of tjatt: the stats at the top, then its messages, links and
// images side by side. A narrow window shows one of them, with tabs.
pub(super) fn draw_profile(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(p) = app.profile.as_ref() else {
        return;
    };
    let (nick, tab, scroll) = (p.nick.clone(), p.tab, p.scroll);
    let Some(b) = app.buffer() else { return };
    let all: Vec<&Buffer> = app.state.buffers.iter().collect();
    let facts = crate::profile::facts(b, &all, &nick);
    // The lines of the nick as a buffer of their own, drawn as the chat draws a log.
    let talk = |l: &&model::Line| matches!(l.kind, Kind::Msg | Kind::Action) && l.by(&nick);
    let log = Buffer {
        lines: b.lines.iter().filter(talk).cloned().collect(),
        nicks: b.nicks.clone(),
        ..Default::default()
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
    profile_head(f, app, head, &nick, &facts);
    if band.height > 0 {
        let [with, words, buffers] = thirds(band);
        profile_talks(f, app, with, &facts);
        profile_words(f, words, &facts);
        profile_buffers(f, app, buffers, &facts);
    }
    if wide {
        let [m, l, i] = thirds(body);
        profile_messages(f, app, m, &log, scroll);
        draw_link_cards(f, app, l, Some(&nick), false, "profile-links");
        draw_images(f, app, i, Some(&nick), "profile-images");
        return;
    }
    let mut x = tabs.x + 1;
    for (i, name) in PROFILE_TABS.iter().enumerate() {
        let width = name.width() as u16 + 2;
        let r = Rect { x, width, ..tabs };
        f.render_widget(Line::from(self::tab(name, i == tab)), r);
        app.tab_hits.push((r, i));
        x += width + 1;
    }
    match tab {
        0 => profile_messages(f, app, body, &log, scroll),
        1 => draw_link_cards(f, app, body, Some(&nick), false, "profile-links"),
        _ => draw_images(f, app, body, Some(&nick), "profile-images"),
    }
}

fn thirds(area: Rect) -> [Rect; 3] {
    Layout::horizontal([Constraint::Fill(1); 3])
        .spacing(1)
        .areas(area)
}

// Who the nick is, its numbers, and from 120 columns when it talks.
fn profile_head(f: &mut Frame, app: &mut App, area: Rect, nick: &str, facts: &Facts) {
    let color = nick_color(nick);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(color))
        .title(Line::from(vec![
            fg(format!(" {} ", t().glyph), color),
            dim("profile "),
        ]))
        .title_bottom(key_row(&[
            ("m", "mention"),
            ("d", "message"),
            ("l", "links in the sidebar"),
            ("Tab", "tabs"),
            ("Esc", "back"),
        ]))
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(theme::mix(color, t().bg, 0.04)).fg(t().fg));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let [who, numbers, when] = Layout::horizontal([
        Constraint::Length(44),
        Constraint::Fill(1),
        Constraint::Length(if area.width >= 120 { 54 } else { 0 }),
    ])
    .spacing(2)
    .areas(inner);
    profile_who(f, app, who, nick, facts);
    let images = image_items(app, Some(nick)).len();
    number_tiles(
        f,
        numbers,
        [
            (facts.msgs.to_string(), "messages", t().accent),
            (format!("{}%", facts.share), "of the talk", t().accent2),
            (facts.avg_words().to_string(), "words/msg", t().success),
            (facts.links.to_string(), "links", t().warning),
            (images.to_string(), "images", t().warning),
            (facts.questions.to_string(), "questions", t().accent),
            (facts.days.to_string(), "active days", t().accent2),
            (format!("{}d", facts.streak), "streak", t().success),
        ],
    );
    if when.width > 0 {
        week_map(f, when, facts, color);
    }
    closer(f, app, area, "profile");
}

pub(super) fn since(time: Option<i64>) -> String {
    time.map_or_else(|| "-".to_string(), |t| age(Local::now().timestamp() - t))
}

// The avatar, the name, the place and the rank.
fn profile_who(f: &mut Frame, app: &mut App, area: Rect, nick: &str, facts: &Facts) {
    let Some(b) = app.buffer() else { return };
    let (what, what_color) =
        mode(b, nick, "in the channel").unwrap_or(("not in the channel", t().dim));
    let rank = if facts.rank > 0 {
        vec![
            bold(format!("#{}", facts.rank), t().warning),
            dim(format!(" of {} talkers", facts.talkers)),
        ]
    } else {
        vec![dim("quiet in the backlog")]
    };
    let cols = 14u16.min(area.width);
    let mut rows = vec![
        Line::from(gradient(nick, nick_color(nick), t().accent2)),
        Line::from(vec![
            fg("● ", what_color),
            bold(what, what_color),
            dim(away(b, nick)),
        ]),
        Line::from(dim(format!("in {}", b.name()))),
    ];
    rows.extend(account(
        b,
        nick,
        area.width.saturating_sub(cols + 2) as usize,
    ));
    rows.extend([
        Line::default(),
        Line::from(rank),
        Line::from(vec![
            dim("seen "),
            fg(format!("{} ago", since(facts.last)), t().soft),
        ]),
    ]);
    let avatar = app.avatar(nick, cols);
    let slot = Rect {
        width: cols,
        height: (avatar.rows as u16).min(area.height),
        ..area
    };
    image(f, slot, &mut avatar.proto);
    let x = area.x + cols + 2;
    let side = Rect {
        x,
        width: area.right().saturating_sub(x),
        ..area
    };
    f.render_widget(Paragraph::new(rows), side);
}

// Two rows of four numbers.
fn number_tiles(f: &mut Frame, area: Rect, tiles: [(String, &str, Color); 8]) {
    let w = (area.width / 4).max(8);
    for (i, (value, label, color)) in tiles.into_iter().enumerate() {
        let r = Rect {
            x: area.x + (i as u16 % 4) * w,
            y: area.y + 1 + (i as u16 / 4) * 4,
            width: w.saturating_sub(1),
            height: 3,
        };
        if r.bottom() > area.bottom() || r.right() > area.right() + 1 {
            continue;
        }
        let edge = Block::new()
            .borders(Borders::LEFT)
            .border_type(BorderType::Thick)
            .border_style(Style::new().fg(theme::mix(color, t().bg, 0.6)))
            .padding(Padding::left(1));
        let rows = vec![Line::from(bold(value, color)), Line::from(dim(label))];
        f.render_widget(Paragraph::new(rows).block(edge), r);
    }
}

// When the nick talks: a week by hour heatmap.
fn week_map(f: &mut Frame, area: Rect, facts: &Facts, color: Color) {
    let max = facts.week.iter().flatten().copied().max().unwrap_or(0);
    let mut rows = vec![Line::from(vec![
        bold("when ", t().accent2),
        dim(format!("· first {} ago", since(facts.first))),
    ])];
    let days = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
    for (name, hours) in days.iter().zip(&facts.week) {
        let mut row = vec![dim(format!("{name} "))];
        row.extend(hours.iter().map(|&n| {
            let c = if n == 0 {
                theme::mix(t().line, t().bg, 0.5)
            } else {
                theme::mix(color, t().bg, 0.3 + 0.7 * n as f32 / max as f32)
            };
            fg("■ ", c)
        }));
        rows.push(Line::from(row));
    }
    let hours: String = (0..24).step_by(6).map(|h| format!("{h:<12}")).collect();
    rows.push(Line::from(dim(format!("   {hours}"))));
    f.render_widget(Paragraph::new(rows), area);
}

fn bar(n: usize, max: usize, w: usize, c: Color) -> [Span<'static>; 2] {
    let k = (n * w).div_ceil(max.max(1)).min(w);
    [
        fg("━".repeat(k), c),
        fg("━".repeat(w - k), theme::mix(t().line, t().bg, 0.5)),
    ]
}

// The nicks that the nick names, and the ones that name it.
fn profile_talks(f: &mut Frame, app: &mut App, area: Rect, facts: &Facts) {
    let inner = framed(f, area, title("talks with"));
    let both = facts.talks_to.iter().chain(&facts.named_by);
    let max = both.map(|(_, n)| *n).max().unwrap_or(1);
    let bar_w = (inner.width as usize).saturating_sub(22).max(4);
    let mut rows = Vec::new();
    for (arrow, list) in [("→", &facts.talks_to), ("←", &facts.named_by)] {
        for (nick, n) in list.iter().take(3) {
            if (rows.len() as u16) < inner.height {
                app.hits
                    .push((row_of(inner, rows.len()), Target::Nick(nick.clone())));
            }
            let color = nick_color(nick);
            let mut row = vec![
                dim(format!("{arrow} ")),
                fg(format!("{:<12} ", fit_left(nick, 12)), color),
            ];
            row.extend(bar(*n, max, bar_w, color));
            row.push(dim(format!(" {n}")));
            rows.push(Line::from(row));
        }
    }
    if rows.is_empty() {
        rows.push(Line::from(dim("names nobody, nobody names it").italic()));
    }
    f.render_widget(Paragraph::new(rows), inner);
}

fn profile_words(f: &mut Frame, area: Rect, facts: &Facts) {
    let inner = framed(f, area, title("top words"));
    let hues = rainbow_stops();
    let max = facts.words_top.first().map_or(1, |w| w.1);
    let mut spans = Vec::new();
    for (i, (word, n)) in facts.words_top.iter().enumerate() {
        let k = 0.5 + 0.5 * *n as f32 / max as f32;
        let color = theme::mix(hues[i % hues.len()], t().bg, k);
        spans.push(if *n * 2 >= max {
            bold(word.as_str(), color)
        } else {
            fg(word.as_str(), color)
        });
        spans.push(fg(format!("{n}  "), t().line));
    }
    let mut rows = vec![Line::from(spans)];
    if let Some(l) = &facts.longest {
        rows.push(Line::default());
        rows.push(Line::from(vec![
            dim("longest "),
            fg(format!("“{l}”"), t().soft).italic(),
        ]));
    }
    f.render_widget(Paragraph::new(rows).wrap(Wrap { trim: true }), inner);
}

fn profile_buffers(f: &mut Frame, app: &mut App, area: Rect, facts: &Facts) {
    let inner = framed(f, area, title("buffers"));
    let hues = rainbow_stops();
    let max = facts.buffers.first().map_or(1, |b| b.1);
    let bar_w = (inner.width as usize).saturating_sub(24).max(4);
    let mut rows = Vec::new();
    for (i, (name, n)) in facts.buffers.iter().enumerate() {
        if (i as u16) < inner.height {
            app.hits
                .push((row_of(inner, i), Target::Buffer(name.clone())));
        }
        let mut row = vec![fg(format!("{:<16} ", fit_left(name, 16)), t().soft)];
        row.extend(bar(*n, max, bar_w, hues[(i * 2) % hues.len()]));
        row.push(dim(format!(" {n}")));
        rows.push(Line::from(row));
    }
    f.render_widget(Paragraph::new(rows), inner);
}

fn profile_messages(f: &mut Frame, app: &App, area: Rect, log: &Buffer, scroll: usize) {
    let inner = framed(
        f,
        area,
        Line::from(vec![
            title("messages"),
            dim(format!("{} ", log.lines.len())),
        ]),
    );
    let ui = UiConfig {
        hide_image_urls: false,
        ..app.ui.clone()
    };
    let chat = chat_rows(
        log,
        inner.width as usize,
        inner.height as usize,
        scroll,
        &ui,
        &Cache::default(),
        ChatOpts::default(),
    );
    f.render_widget(Paragraph::new(chat.rows), inner);
}

// The hours under a chart.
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

// The stats of one day: the numbers, the hours, a leaderboard, who talks when, words and
// mentions. Left and Right go to the other days.
pub(super) fn draw_daily(f: &mut Frame, app: &mut App, area: Rect) {
    let back = app.daily.unwrap_or(0);
    let Some(b) = app.buffer() else { return };
    let days = daily::days(b);
    let Some(date) = days.iter().rev().nth(back).copied() else {
        let p = Paragraph::new(dim("no messages yet").italic()).block(panel(title("daily")));
        f.render_widget(p, area);
        closer(f, app, area, "daily");
        return;
    };
    let day = daily::day(b, date);
    let name = Line::from(vec![
        Span::raw(" "),
        chip(t().glyph, t().bg, t().accent2),
        bold(
            format!(" {} · {} ", b.name(), date.format("%A %-d %B %Y")),
            t().bright,
        ),
        dim(format!("day {} of {} ", days.len() - back, days.len())),
    ]);
    let [head, top, bottom] = Layout::vertical([
        Constraint::Length(7),
        Constraint::Fill(1),
        Constraint::Length(10),
    ])
    .spacing(1)
    .areas(area);
    daily_head(f, head, name, &day);
    closer(f, app, head, "daily");
    let [board, when] = halves(top);
    leaderboard(f, app, board, &day);
    who_talks_when(f, app, when, &day);
    let [words, nicks] = halves(bottom);
    count_list(f, words, "top words", &day.words_top, |_| t().fg);
    count_list(f, nicks, "most mentioned", &day.mentioned, nick_color);
}

fn halves(area: Rect) -> [Rect; 2] {
    Layout::horizontal([Constraint::Fill(1); 2])
        .spacing(1)
        .areas(area)
}

// The numbers and the hours of the day.
fn daily_head(f: &mut Frame, area: Rect, name: Line, day: &Day) {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t().accent2))
        .title(name)
        .title_bottom(key_row(&[("←/→", "other days"), ("Esc", "back")]))
        .padding(Padding::horizontal(1))
        .style(Style::new().bg(t().bg).fg(t().fg));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let mut numbers = vec![
        (day.msgs.to_string(), "messages".to_string(), t().accent),
        (day.board.len().to_string(), "people".into(), t().accent2),
        (day.words.to_string(), "words".into(), t().success),
        (day.links.to_string(), "links".into(), t().warning),
        (
            format!("{}/{}", day.joins, day.parts),
            "joins/parts".into(),
            t().soft,
        ),
    ];
    if let Some((h, n)) = day.busiest() {
        numbers.push((format!("{h:02}:00"), format!("busiest ({n})"), t().error));
    }
    let numbers = numbers
        .into_iter()
        .flat_map(|(value, label, c)| [bold(value, c), dim(format!(" {label}   "))]);
    let [nums, spark, hours] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .areas(inner);
    f.render_widget(Line::from_iter(numbers), nums);
    let per = (inner.width as usize / 24).clamp(1, 6);
    let bars = day.hours.iter().flat_map(|&h| std::iter::repeat_n(h, per));
    f.render_widget(
        Sparkline::default()
            .data(bars.collect::<Vec<_>>())
            .style(Style::new().fg(t().accent)),
        Rect {
            width: ((24 * per) as u16).min(spark.width),
            ..spark
        },
    );
    f.render_widget(Line::from(dim(axis(per))), hours);
}

fn leaderboard(f: &mut Frame, app: &mut App, area: Rect, day: &Day) {
    let inner = framed(f, area, title("leaderboard"));
    let max = day.board.first().map_or(1, |t| t.msgs.max(1));
    let bar_w = (inner.width as usize).saturating_sub(36).max(4);
    let medals = [t().warning, t().soft, t().accent2];
    let mut rows = Vec::new();
    for (i, who) in day.board.iter().enumerate().take(inner.height as usize) {
        app.hits
            .push((row_of(inner, i), Target::Nick(who.nick.clone())));
        let medal = medals.get(i).map_or(Span::raw("  "), |c| bold("◆ ", *c));
        let color = nick_color(&who.nick);
        let n = (who.msgs * bar_w).div_ceil(max);
        rows.push(Line::from(vec![
            dim(format!("{:>2} ", i + 1)),
            medal,
            bold(format!("{:<14}", fit_left(&who.nick, 14)), color),
            fg("█".repeat(n), color),
            fg("░".repeat(bar_w - n), t().line),
            bold(format!(" {:>4}", who.msgs), t().bright),
            dim(format!(" {:>3}%", who.msgs * 100 / day.msgs.max(1))),
            dim(format!(" {:>5}w", who.words)),
        ]));
    }
    f.render_widget(Paragraph::new(rows), inner);
}

fn who_talks_when(f: &mut Frame, app: &mut App, area: Rect, day: &Day) {
    let inner = framed(f, area, title("who talks when"));
    let per = ((inner.width as usize).saturating_sub(15) / 24).clamp(1, 3);
    let max = day.board.iter().flat_map(|t| t.hours).max().unwrap_or(1);
    let mut rows = vec![Line::from(dim(format!("{:15}{}", "", axis(per))))];
    let room = inner.height.saturating_sub(1) as usize;
    for (i, who) in day.board.iter().enumerate().take(room) {
        app.hits
            .push((row_of(inner, i + 1), Target::Nick(who.nick.clone())));
        let color = nick_color(&who.nick);
        let mut row = vec![fg(format!("{:<14} ", fit_left(&who.nick, 14)), color)];
        row.extend(who.hours.iter().map(|&n| {
            let c = if n == 0 { t().line } else { color };
            fg(shade(n, max).repeat(per), c)
        }));
        rows.push(Line::from(row));
    }
    f.render_widget(Paragraph::new(rows), inner);
}

fn count_list(
    f: &mut Frame,
    area: Rect,
    name: &str,
    items: &[(String, usize)],
    color: impl Fn(&str) -> Color,
) {
    let inner = framed(f, area, title(name));
    let room = (inner.width as usize).saturating_sub(4);
    let rows: Vec<Line> = items
        .iter()
        .take(inner.height as usize)
        .map(|(w, n)| {
            Line::from(vec![
                dim(format!("{n:>3} ")),
                fg(fit_left(w, room), color(w)),
            ])
        })
        .collect();
    f.render_widget(Paragraph::new(rows), inner);
}
