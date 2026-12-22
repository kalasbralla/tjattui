use super::*;

pub(super) fn menu_button(f: &mut Frame, app: &mut App, x: u16, y: u16) {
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

pub(super) fn draw_hints(f: &mut Frame, app: &App) {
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

pub(super) fn draw_menu(f: &mut Frame, app: &mut App) {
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
pub(super) fn lift(f: &mut Frame, rect: Rect, dim: bool) {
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
pub(super) fn hover(f: &mut Frame, app: &mut App) {
    let Some(pos) = app.hover else {
        return;
    };
    let popup = app.popup_open() || app.viewer.is_some() || app.video_full;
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
        || app.set_hits.iter().any(|(r, _)| r.contains(pos))
        || app.closers.iter().any(|(r, _)| r.contains(pos))
        || app.info_hits.iter().any(|(r, _)| r.contains(pos))
        || app.tab_hits.iter().any(|(r, _)| r.contains(pos));
    if target != app.pointer {
        app.pointer = target;
        crate::term::set_pointer(target);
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
pub(super) fn hover_card(f: &mut Frame, app: &mut App, nick: &str, row: u16, x: u16) {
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
        Style::new().fg(t().dim),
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

pub(super) fn draw_picker(f: &mut Frame, app: &mut App) {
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
    let skip = (cur + 1).saturating_sub(inner.height as usize);
    app.menu_skip = skip;
    for (i, th) in all.iter().enumerate().skip(skip) {
        let y = inner.y + (i - skip) as u16;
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
        height: ((all.len() - skip) as u16).min(inner.height),
        ..inner
    });
}

pub(super) fn draw_viewer(f: &mut Frame, app: &mut App) {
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
pub(super) fn marked(text: &str, q: &str, w: usize) -> Vec<Span<'static>> {
    let text = fit_left(text, w);
    let lower = text.to_lowercase();
    let q = q.to_lowercase();
    let at = (lower.len() == text.len() && !q.is_empty())
        .then(|| lower.find(&q))
        .flatten()
        .filter(|&i| text.is_char_boundary(i) && text.is_char_boundary(i + q.len()));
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
pub(super) fn draw_search(f: &mut Frame, app: &mut App) {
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
    let skip = (sel + 1).saturating_sub(list.height as usize / 2);
    app.menu_skip = skip;
    for (i, hit) in hits.iter().enumerate().skip(skip) {
        let y = list.y + (i - skip) as u16 * 2;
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

pub(super) fn draw_switcher(f: &mut Frame, app: &mut App) {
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

// A link as a search result: the address, the title, the facts and the text, then each post of
// it in the buffer with the replies after it. A click on a post jumps to it in the chat.
pub(super) fn draw_link_info(f: &mut Frame, app: &mut App) {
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
    let mut info_posts = Vec::new();
    for (n, &i) in posts.iter().enumerate() {
        let l = &b.lines[i];
        let who = nick_of(l);
        let jump = InfoHit::Jump(l.time, l.message.clone());
        info_posts.push(jump.clone());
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
    app.info_posts = info_posts;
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

// The full topic, then the changes of the topic, newest first.
pub(super) fn draw_topic(f: &mut Frame, app: &mut App) {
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

// F1: the sections at the left, the rows of the open section, and the help of the selected row.
pub(super) fn draw_settings(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(page) = app.settings else { return };
    let want = keys_width();
    let keys_w = if area.width >= want + 64 { want } else { 0 };
    let [left, right] = Layout::horizontal([Constraint::Fill(1), Constraint::Length(keys_w)])
        .spacing(u16::from(keys_w > 0))
        .areas(area);
    if keys_w > 0 {
        f.render_widget(keys_panel(), right);
    }
    let foot = match (&app.notice, &app.conn) {
        (Some(n), _) => format!(" {n} "),
        (None, Conn::Up(v)) => format!(" connected to WeeChat {v} "),
        _ => String::new(),
    };
    let block = panel(title("settings"))
        .title_bottom(Line::from(Span::styled(foot, Style::new().fg(t().dim))));
    let inner = block.inner(left);
    f.render_widget(block, left);
    let [tabs, _, body] = Layout::horizontal([
        Constraint::Length(12),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(inner);
    for (i, name) in SECTIONS.iter().enumerate().take(tabs.height as usize) {
        let r = Rect {
            y: tabs.y + i as u16,
            height: 1,
            ..tabs
        };
        let on = i == page.tab;
        let line = Line::from(vec![
            Span::styled(if on { "▌ " } else { "  " }, Style::new().fg(t().accent)),
            Span::styled(
                *name,
                if on {
                    Style::new().fg(t().bright).bold()
                } else {
                    Style::new().fg(t().soft)
                },
            ),
        ]);
        let bg = if on { t().overlay } else { t().surface };
        f.render_widget(Paragraph::new(line).style(Style::new().bg(bg)), r);
        app.set_hits.push((r, Hit::Tab(i)));
    }
    let [list, _, help] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(2),
    ])
    .areas(body);
    let rows = settings::rows(app, page.tab);
    // A buffer can close while the page is open.
    let sel = page.row.min(rows.len().saturating_sub(1));
    app.settings = Some(Page { row: sel, ..page });
    let mut ui = app.ui.clone();
    let label_w = (list.width as usize).saturating_sub(18).min(34);
    let skip = (sel + 1).saturating_sub(list.height as usize);
    for (i, row) in rows
        .iter()
        .enumerate()
        .skip(skip)
        .take(list.height as usize)
    {
        let r = Rect {
            y: list.y + (i - skip) as u16,
            height: 1,
            ..list
        };
        let on = i == sel;
        let switch = |on: bool| {
            if on {
                Span::styled("● on", Style::new().fg(t().success).bold())
            } else {
                Span::styled("○ off", Style::new().fg(t().dim))
            }
        };
        let editing = app.editing.as_ref().filter(|_| on);
        let (value, steps) = match &row.value {
            Value::Switch(flag) => (switch(*flag(&mut ui)), false),
            Value::Panel(p) => (switch(ui.panels.iter().any(|q| q == p)), false),
            Value::Buffer(n) => (switch(!ui.hidden_buffers.contains(n)), false),
            Value::Step(show, _) => (Span::raw(show(&ui)), true),
            Value::Theme => (Span::raw(t().name.clone()), true),
            Value::Text(_) | Value::Ignore if editing.is_some() => (
                Span::styled(
                    format!(" {}▏", editing.map_or("", |s| s)),
                    Style::new().fg(t().bright).bg(t().overlay).bold(),
                ),
                false,
            ),
            Value::Text(field) => (chip(field(&mut ui).clone(), t().bg, t().accent), false),
            Value::Ignored(_) => (Span::styled("× remove", Style::new().fg(t().error)), false),
            Value::Ignore => (Span::styled("+ add", Style::new().fg(t().accent)), false),
        };
        let label = fit_left(&row.label, label_w);
        let pad = label_w.saturating_sub(label.width()) + 1;
        let mut spans = vec![Span::styled(
            format!(" {label}{}", " ".repeat(pad)),
            Style::new().fg(if on { t().bright } else { t().fg }),
        )];
        let x = r.x + label_w as u16 + 2;
        let w = value.width() as u16;
        let mut hit = |x: u16, w: u16, h: Hit| {
            let r = Rect { x, width: w, ..r }.intersection(r);
            app.set_hits.push((r, h));
        };
        if steps {
            let arrow = Style::new().fg(t().accent2).bold();
            hit(x, 2, Hit::Step(i, -1));
            hit(x + 2 + w, 2, Hit::Step(i, 1));
            spans.push(Span::styled("‹ ", arrow));
            spans.push(value.style(Style::new().fg(t().bright).bold()));
            spans.push(Span::styled(" ›", arrow));
        } else {
            hit(x, w, Hit::Act(i));
            spans.push(value);
        }
        hit(r.x, r.width, Hit::Row(i));
        let used = Line::from(spans.clone()).width();
        let gap = (label_w + 24).saturating_sub(used).max(2);
        spans.push(Span::styled(
            format!("{}{}", " ".repeat(gap), row.key),
            Style::new().fg(t().dim),
        ));
        let bg = if on { t().overlay } else { t().surface };
        f.render_widget(
            Paragraph::new(Line::from(spans)).style(Style::new().bg(bg)),
            r,
        );
    }
    let text = match &app.editing {
        Some(_) => "Type the text. Enter keeps it, Esc goes back.",
        None => rows.get(sel).map_or("", |r| r.help),
    };
    f.render_widget(
        Paragraph::new(text)
            .style(Style::new().fg(t().soft).italic())
            .wrap(Wrap { trim: true })
            .block(Block::new().padding(Padding::left(1))),
        help,
    );
}

// The width of the keys panel: a key column of 16 cells, the longest text, and 2 borders and
// 2 cells of padding.
pub(super) fn keys_width() -> u16 {
    KEYS.iter()
        .map(|(k, what)| k.width().max(16) + what.width() + 4)
        .max()
        .unwrap_or(0) as u16
}

pub(super) fn keys_panel() -> Paragraph<'static> {
    let rows: Vec<Line> = KEYS
        .iter()
        .map(|(k, what)| {
            Line::from(vec![
                Span::styled(format!("{k:<16}"), Style::new().fg(t().accent).bold()),
                Span::styled(*what, Style::new().fg(t().fg)),
            ])
        })
        .collect();
    Paragraph::new(rows).block(panel(title("keys")))
}
