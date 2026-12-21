use super::*;

// The page of a nick, as the profile of tjatt: the stats at the top, then its messages, links and
// images side by side. A narrow window shows one of them, with tabs.
pub(super) fn draw_profile(f: &mut Frame, app: &mut App, area: Rect) {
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
            chip("d", t().accent, t().overlay),
            Span::styled(" message  ", Style::new().fg(t().dim)),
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

pub(super) fn axis(cols_per_hour: usize) -> String {
    let mut out = String::new();
    for h in [0usize, 6, 12, 18, 23] {
        let col = h * cols_per_hour;
        out.push_str(&" ".repeat(col.saturating_sub(out.width())));
        out.push_str(&h.to_string());
    }
    out
}

// The shade of a count in a heatmap cell.
pub(super) fn shade(n: u64, max: u64) -> &'static str {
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
    // Words and mentions.
    let [words, ment] = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)])
        .spacing(1)
        .areas(bottom);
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
