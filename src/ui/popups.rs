use super::*;

// A row of the link popup, and what a click on it does.
type InfoRow = (Line<'static>, Option<InfoHit>);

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
    let n = MENU.len();
    let h = n as u16 + 2;
    let width = 30.min(area.width);
    let rect = Rect {
        x: button.x.min(area.right().saturating_sub(width)),
        y: below(area, button.y, h),
        width,
        height: h.min(area.height),
    };
    let block = popup(title("menu"));
    let inner = block.inner(rect);
    let row = |(i, (label, key)): (usize, &(&'static str, &'static str))| {
        let pad = (inner.width as usize).saturating_sub(5 + label.width() + key.width());
        Line::from(vec![
            chip(hint_label(i, n), t().bg, t().accent2),
            Span::raw(" "),
            fg(*label, t().fg),
            Span::raw(" ".repeat(pad)),
            dim(*key),
        ])
    };
    let rows: Vec<Line> = MENU.iter().enumerate().map(row).collect();
    lift(f, rect, true);
    f.render_widget(Paragraph::new(rows).block(block), rect);
    app.menu_rect = Some(inner);
}

// The top of a box of this height under a row, or above it when there is no room.
fn below(area: Rect, row: u16, h: u16) -> u16 {
    if row + 1 + h <= area.bottom() {
        row + 1
    } else {
        row.saturating_sub(h)
    }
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
    let nick = nick_at(app, pos).filter(|_| !popup);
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
    let color = nick_color(&name);
    let Some((x, lit)) = light_up(f.buffer_mut(), r, theme::mix(color, t().bg, 0.32)) else {
        return;
    };
    hover_card(f, app, &name, r.y, x);
    if app.hover_nick.as_deref() != Some(name.as_str()) {
        app.ask_account(&name);
        if app.ui.effects {
            let effect = fx::fade_from(color, t().bg, (260, Interpolation::QuadOut));
            app.fx.add_unique_effect("hover", on_text(effect, lit));
        }
    }
    app.hover_nick = Some(name);
}

fn nick_at(app: &App, pos: Position) -> Option<(Rect, String)> {
    let named = app.nick_hits.iter().find(|(r, _)| r.contains(pos)).cloned();
    named.or_else(|| {
        app.hits.iter().find_map(|(r, t)| match t {
            Target::Nick(n) if r.contains(pos) => Some((*r, n.clone())),
            _ => None,
        })
    })
}

// Makes a pill of a name on the screen. Returns where the name starts, and the pill.
fn light_up(buf: &mut ratatui::buffer::Buffer, r: Rect, glow: Color) -> Option<(u16, Rect)> {
    let (row, area) = (r.y, buf.area);
    // Only the cells of the name: a nick cell can have padding.
    let mut cells = (r.x..r.right()).filter(|&x| x < area.right() && buf[(x, row)].symbol() != " ");
    let a = cells.next()?;
    let b = cells.next_back().unwrap_or(a);
    for x in a..=b {
        let c = &mut buf[(x, row)];
        c.set_bg(glow);
        c.set_fg(t().bright);
        c.modifier.insert(Modifier::BOLD);
    }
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
    let x = a.saturating_sub(1);
    let pill = Rect {
        x,
        y: row,
        width: (b + 2).min(area.right()) - x,
        height: 1,
    };
    Some((a, pill))
}

// A small card next to a hovered nick: its mode, place, numbers and last message.
pub(super) fn hover_card(f: &mut Frame, app: &mut App, nick: &str, row: u16, x: u16) {
    let Some(b) = app.buffer() else { return };
    let all: Vec<&Buffer> = app.state.buffers.iter().collect();
    let facts = crate::profile::facts(b, &all, nick);
    let color = nick_color(nick);
    let (what, _) = mode(b, nick, "member").unwrap_or(("not here", t().dim));
    let mut talk = b.lines.iter().rev().filter(|l| l.talk());
    let last = talk.find(|l| l.by(nick));
    let w = 44u16;
    let mut name = vec![fg(format!("{} ", crate::icons::nick(&t().name)), color)];
    name.extend(gradient(nick, color, t().accent2));
    name.push(dim(format!("  {what}{}", away(b, nick))));
    let rank = match facts.rank {
        0 => "-".to_string(),
        n => format!("#{n}"),
    };
    let mut rows = vec![
        Line::from(name),
        Line::from(vec![
            bold(facts.msgs.to_string(), t().accent),
            dim(" msgs  "),
            bold(format!("{}%", facts.share), t().accent2),
            dim(" of talk  "),
            bold(rank, t().warning),
            dim(format!("  seen {}", since(facts.last))),
        ]),
    ];
    rows.extend(account(b, nick, w as usize - 4));
    if let Some(l) = last {
        let text = fit_left(&format!("“{}”", l.message), w as usize - 4);
        rows.push(Line::from(fg(text, t().soft).italic()));
    }
    rows.push(Line::from(dim("click for the profile")));
    let h = rows.len() as u16 + 2;
    let area = f.area();
    let rect = Rect {
        x: x.min(area.right().saturating_sub(w + 2)),
        y: below(area, row, h),
        width: w.min(area.width),
        height: h,
    };
    let block = popup("")
        .border_style(Style::new().fg(color))
        .padding(Padding::horizontal(1));
    lift(f, rect, false);
    f.render_widget(Paragraph::new(rows).block(block), rect);
}

// The box of a popup with a list.
fn list_box(name: &str, keys: &[(&'static str, &str)]) -> Block<'static> {
    popup(Line::from(vec![Span::raw(" "), title(name)]))
        .title_bottom(key_row(keys))
        .padding(Padding::new(1, 1, 1, 0))
}

// The first row of a popup with a query, and the cursor in it. Returns the area of the hits.
fn query_row(
    f: &mut Frame,
    area: Rect,
    mark: &'static str,
    query: &str,
    hint: &'static str,
    note: String,
) -> Rect {
    let text = if query.is_empty() {
        dim(hint).italic()
    } else {
        bold(query, t().bright)
    };
    let row = Line::from(vec![bold(mark, t().accent2), text, dim(note)]);
    f.render_widget(row, Rect { height: 1, ..area });
    let x = area.x + 2 + query.width() as u16;
    f.set_cursor_position((x.min(area.right()), area.y));
    Rect {
        y: area.y + 2,
        height: area.height.saturating_sub(2),
        ..area
    }
}

// The background of the selected row.
pub(super) fn row_style(on: bool) -> Style {
    if on {
        Style::new().bg(t().overlay)
    } else {
        Style::new()
    }
}

pub(super) fn draw_picker(f: &mut Frame, app: &mut App) {
    if app.theme_picker.is_none() {
        return;
    }
    let all = theme::all();
    let rect = centered(f.area(), 46, all.len() as u16 + 4);
    let keys = [("Up/Down", "try"), ("Enter", "keep"), ("Esc", "back")];
    let block = list_box("themes", &keys);
    let inner = block.inner(rect);
    lift(f, rect, false);
    f.render_widget(block, rect);
    let height = inner.height as usize;
    let cur = theme::index();
    let skip = (cur + 1).saturating_sub(height);
    for (i, th) in all.iter().enumerate().skip(skip).take(height) {
        let on = i == cur;
        let name = format!("{:<22}", th.name);
        let mut spans = vec![
            fg(if on { " ▶ " } else { "   " }, th.accent),
            fg(format!("{} ", th.glyph), th.accent2),
            if on {
                bold(name, th.bright)
            } else {
                fg(name, th.fg)
            },
        ];
        let colors = [th.accent, th.accent2, th.success, th.warning, th.error];
        spans.extend(colors.map(|c| fg("● ", c)));
        let line = Line::from(spans).style(Style::new().bg(th.bg));
        f.render_widget(line, row_of(inner, i - skip));
    }
    app.menu_skip = skip;
    app.menu_rect = Some(Rect {
        height: ((all.len() - skip) as u16).min(inner.height),
        ..inner
    });
}

pub(super) fn draw_viewer(f: &mut Frame, app: &mut App) {
    let font = app.font_size();
    let area = f.area();
    let key = |k: &'static str, what: &'static str| {
        [chip(k, t().accent, t().overlay), dim(format!(" {what}  "))]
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
            dim(format!(
                " {} ",
                fit_left(
                    &url,
                    (area.width as usize).saturating_sub(label.width() + 10)
                )
            )),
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
            fg(text[..i].to_string(), t().fg),
            Span::styled(
                text[i..i + q.len()].to_string(),
                Style::new().fg(t().bg).bg(t().warning).bold(),
            ),
            fg(text[i + q.len()..].to_string(), t().fg),
        ],
        None => vec![fg(text, t().fg)],
    }
}

// C-f: the hits, newest first, two rows each. Enter or a click jumps to the line.
pub(super) fn draw_search(f: &mut Frame, app: &mut App) {
    let Some(s) = &app.search else { return };
    if s.scope == Scope::Links {
        return draw_link_search(f, app);
    }
    let hits = app.search_hits();
    let area = f.area();
    let h = (hits.len() as u16 * 2 + 6)
        .max(8)
        .min(area.height.saturating_sub(4));
    let rect = centered(area, 96, h);
    let scope = match s.scope {
        Scope::All => "all buffers",
        _ => "this buffer",
    };
    let block = list_box(
        "search",
        &[("Tab", scope), ("Enter", "jump"), ("Esc", "close")],
    );
    let inner = block.inner(rect);
    lift(f, rect, true);
    f.render_widget(block, rect);
    let count = format!("   {} hits", hits.len());
    let list = query_row(f, inner, "⌕ ", &s.query, "type to search", count);
    let now = Local::now().timestamp();
    let fit = list.height as usize / 2;
    let skip = (s.sel + 1).saturating_sub(fit);
    for (i, hit) in hits.iter().enumerate().skip(skip).take(fit) {
        let on = i == s.sel;
        let head = Line::from(vec![
            fg(if on { "▶ " } else { "  " }, t().accent),
            bold(format!("{} ", hit.name), t().accent2),
            fg(hit.nick.clone(), nick_color(&hit.nick)),
            dim(format!(" · {}", age(now - hit.time))),
        ]);
        let mut text = vec![Span::raw("  ")];
        let width = (list.width as usize).saturating_sub(2);
        text.extend(marked(&hit.message, &s.query, width));
        let r = Rect {
            height: 2,
            ..row_of(list, (i - skip) * 2)
        };
        f.render_widget(
            Paragraph::new(vec![head, Line::from(text)]).style(row_style(on)),
            r,
        );
    }
    app.menu_skip = skip;
    app.menu_rect = Some(Rect {
        height: (hits.len() as u16 * 2).min(list.height),
        ..list
    });
}

// The text with the letters that match in the warning color. It starts at `from` in the text
// that was searched.
fn lit(text: &str, at: &[u32], from: usize, style: Style) -> Vec<Span<'static>> {
    text.graphemes(true)
        .enumerate()
        .map(|(n, g)| {
            if at.contains(&((from + n) as u32)) {
                bold(g.to_string(), t().warning)
            } else {
                Span::styled(g.to_string(), style)
            }
        })
        .collect()
}

// The links of all buffers: the title, then the address, who, where and when.
fn draw_link_search(f: &mut Frame, app: &mut App) {
    let Some(s) = &app.search else { return };
    let hits = app.link_hits();
    let area = f.area();
    let h = (hits.len() as u16 * 2 + 6)
        .max(8)
        .min(area.height.saturating_sub(4));
    let rect = centered(area, 96, h);
    let keys = [("Tab", "links"), ("Enter", "details"), ("Esc", "close")];
    let block = list_box("search", &keys);
    let inner = block.inner(rect);
    lift(f, rect, true);
    f.render_widget(block, rect);
    let count = format!("   {} found", hits.len());
    let hint = "type a part of a title, an address or a nick";
    let list = query_row(f, inner, "⌕ ", &s.query, hint, count);
    let now = Local::now().timestamp();
    let width = (list.width as usize).saturating_sub(4);
    let fit = list.height as usize / 2;
    let skip = (s.sel + 1).saturating_sub(fit);
    for (i, h) in hits.iter().enumerate().skip(skip).take(fit) {
        let on = i == s.sel;
        let icon = crate::icons::site(&h.url, h.video);
        let mut head = vec![
            fg(if on { "▶ " } else { "  " }, t().accent),
            fg(format!("{icon} "), t().accent),
        ];
        let after = h.title.graphemes(true).count() + 1;
        let name = Style::new().fg(if on { t().bright } else { t().fg }).bold();
        // A link with no title has its address in both rows.
        let (title, from) = if h.title.is_empty() {
            (&h.address, after)
        } else {
            (&h.title, 0)
        };
        head.extend(lit(&fit_left(title, width), &h.at, from, name));
        let mut tail = Vec::new();
        if !h.nick.is_empty() {
            tail = vec![dim(" · "), fg(fit_left(&h.nick, 20), nick_color(&h.nick))];
        }
        tail.push(dim(format!(
            " · {} · {}",
            fit_left(&h.name, 20),
            age(now - h.time)
        )));
        let address = fit_left(&h.address, width.saturating_sub(width_of(&tail)));
        let mut row = vec![Span::raw("    ")];
        row.extend(lit(&address, &h.at, after, Style::new().fg(t().soft)));
        row.extend(tail);
        let r = Rect {
            height: 2,
            ..row_of(list, (i - skip) * 2)
        };
        let rows = vec![Line::from(head), Line::from(row)];
        f.render_widget(Paragraph::new(rows).style(row_style(on)), r);
    }
    app.menu_skip = skip;
    app.menu_rect = Some(Rect {
        height: (hits.len() as u16 * 2).min(list.height),
        ..list
    });
}

pub(super) fn draw_switcher(f: &mut Frame, app: &mut App) {
    let Some(sw) = &app.switcher else { return };
    let hits = app.switcher_hits();
    let rect = centered(f.area(), 56, hits.len() as u16 + 6);
    let keys = [("Up/Down", "pick"), ("Enter", "open"), ("Esc", "close")];
    let block = list_box("jump to", &keys);
    let inner = block.inner(rect);
    lift(f, rect, true);
    f.render_widget(block, rect);
    let hint = "type a part of a name";
    let list = query_row(f, inner, "› ", &sw.query, hint, String::new());
    let width = list.width as usize;
    for (i, (b, at)) in hits.iter().enumerate().take(list.height as usize) {
        let on = i == sw.sel;
        let badge = badge(b);
        let kind = match b.kind.as_str() {
            "channel" => "channel",
            "private" => "message",
            _ => "buffer",
        };
        let name = fit_left(b.name(), width.saturating_sub(19 + badge.width()));
        let pad = width.saturating_sub(5 + name.width() + kind.len() + 1 + badge.width());
        let mut line = vec![fg(if on { "▶ " } else { "  " }, t().accent)];
        let color = if on { t().bright } else { t().fg };
        line.push(dim(format!("{:>2} ", b.number)));
        line.extend(lit(&name, at, 0, Style::new().fg(color)));
        line.extend([Span::raw(" ".repeat(pad)), dim(format!("{kind} ")), badge]);
        f.render_widget(Line::from(line).style(row_style(on)), row_of(list, i));
    }
    app.menu_rect = Some(Rect {
        height: (hits.len() as u16).min(list.height),
        ..list
    });
}

// The box of a popup with a text to read.
fn text_box(name: &str, keys: &[(&str, &str)]) -> Block<'static> {
    let mut row = Vec::new();
    for (i, (key, what)) in keys.iter().enumerate() {
        let lead = if i == 0 { " " } else { "" };
        let gap = if i + 1 < keys.len() { "  " } else { " " };
        row.push(bold(format!("{lead}{key} "), t().accent));
        row.push(dim(format!("{what}{gap}")));
    }
    popup(Line::from(vec![
        Span::raw(" "),
        fg(format!("{} ", t().glyph), t().accent),
        title(name),
    ]))
    .title_bottom(Line::from(row).right_aligned())
    .padding(Padding::new(2, 2, 1, 1))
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
    let (_, small) = card_of(app, &url);
    let gap = small.map_or(0, |(c, _)| c as usize + 2);
    let mut rows = link_head(app, &url, iw.saturating_sub(gap).max(10));
    let least = small.map_or(0, |(_, r)| r).max(rows.len());
    rows.resize(least + 1, (Line::default(), None));
    let (posts, jumps) = link_posts(b, &url, iw);
    rows.extend(posts);
    app.info_posts = jumps;
    let h = (rows.len() as u16 + 4).min(area.height.saturating_sub(2));
    let rect = centered(area, w, h);
    let keys = [
        ("o", "open"),
        ("y", "copy"),
        ("j 1-5", "jump"),
        ("Esc", "close"),
    ];
    let block = text_box("link", &keys);
    let inner = block.inner(rect);
    lift(f, rect, true);
    let (lines, acts): (Vec<Line>, Vec<_>) = rows.into_iter().unzip();
    f.render_widget(Paragraph::new(lines).block(block), rect);
    let seen = acts.into_iter().enumerate().take(inner.height as usize);
    app.info_hits = seen
        .filter_map(|(i, act)| Some((row_of(inner, i), act?)))
        .collect();
    if let Some((c, r)) = small
        && let Some(m) = app.previews.get_mut(&url).and_then(Preview::mini_mut)
    {
        let slot = Rect {
            x: inner.right().saturating_sub(c),
            y: inner.y,
            width: c.min(inner.width),
            height: (r as u16).min(inner.height),
        };
        image(f, slot, &mut m.proto);
    }
    app.info_rect = Some(rect);
}

// The address, the title, the facts and the text of a link.
fn link_head(app: &App, url: &str, w: usize) -> Vec<InfoRow> {
    let (card, _) = card_of(app, url);
    let (host, path) = split_url(url);
    let icon = crate::icons::site(url, card.is_some_and(|c| c.video));
    let mut addr = vec![
        fg(format!("{icon} "), t().accent),
        bold(host.to_string(), t().success),
    ];
    for c in path.split('/').filter(|s| !s.is_empty()).take(4) {
        addr.push(dim(" › "));
        addr.push(fg(c.to_string(), t().soft));
    }
    let mut rows = vec![(Line::from(fit_spans(addr, w)), Some(InfoHit::Open))];
    let name = card.map(|c| c.title.clone()).filter(|s| !s.is_empty());
    let name = name.unwrap_or_else(|| format!("{host}{}", path.trim_end_matches('/')));
    for r in wrap(&name, w).into_iter().take(2) {
        let text = bold(name[r].to_string(), t().accent).underlined();
        rows.push((Line::from(text), Some(InfoHit::Open)));
    }
    if let Some(c) = card {
        let mut facts = vec![bold(c.site.clone(), t().accent2)];
        facts.extend(card_meta(c).iter().map(|m| dim(format!(" · {m}"))));
        rows.push((Line::from(fit_spans(facts, w)), None));
        for r in wrap(&c.text, w).into_iter().take(5) {
            rows.push((Line::from(fg(c.text[r].to_string(), t().soft)), None));
        }
    } else {
        let state = match app.previews.get(url) {
            Some(Preview::Loading) => "loading the page",
            _ => "no preview of this page",
        };
        rows.push((Line::from(dim(state).italic()), None));
    }
    rows
}

// The newest 5 posts of a link, each with the lines that came in the 15 minutes after it, and
// the jump to each post.
fn link_posts(b: &Buffer, url: &str, w: usize) -> (Vec<InfoRow>, Vec<InfoHit>) {
    let now = Local::now().timestamp();
    let all = b.lines.iter().enumerate().rev();
    let posts: Vec<(usize, &model::Line)> = all
        .filter(|(_, l)| l.links().any(|u| u == url))
        .take(5)
        .collect();
    let count = match posts.len() {
        1 => "posted once".to_string(),
        n => format!("posted {n} times"),
    };
    let mut rows: Vec<InfoRow> = vec![(Line::from(vec![title("discussion"), dim(count)]), None)];
    let jump = |l: &model::Line| InfoHit::Jump(l.time, l.message.clone());
    for (n, (i, l)) in posts.iter().enumerate() {
        let who = nick_of(l);
        let color = nick_color(&who);
        let head = Line::from(vec![
            chip((n + 1).to_string(), t().bg, t().accent2),
            Span::raw(" "),
            bold(who, color),
            dim(format!("  {} · {} ago", clock(l.time), age(now - l.time))),
        ]);
        rows.push((head, Some(jump(l))));
        let text = l.message.replace(url, "🔗");
        let text = text.trim();
        if !text.is_empty() && text != "🔗" {
            let text = fg(fit_left(text, w.saturating_sub(4)), t().fg);
            rows.push((Line::from(vec![Span::raw("    "), text]), Some(jump(l))));
        }
        let replies = b.lines[i + 1..]
            .iter()
            .filter(|r| matches!(r.kind, Kind::Msg | Kind::Action))
            .take_while(|r| r.time - l.time <= 900)
            .take(4);
        for r in replies {
            let who = nick_of(r);
            let color = nick_color(&who);
            let text = fit_left(&r.message, w.saturating_sub(8 + who.width()));
            let row = Line::from(vec![
                fg("    ↳ ", t().line),
                fg(who, color),
                fg(format!(" {text}"), t().soft),
            ]);
            rows.push((row, Some(jump(r))));
        }
    }
    let jumps = posts.iter().map(|(_, l)| jump(l)).collect();
    (rows, jumps)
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
    let topic = b.topic();
    if topic.is_empty() {
        rows.push(Line::from(dim("no topic").italic()));
    }
    let keys = match &app.topic_edit {
        Some((text, cur)) => {
            rows.extend(topic_field(text, *cur, inner_w));
            [("Enter", "set the topic"), ("Esc", "stop editing")]
        }
        None => {
            let text = wrap(&topic, inner_w).into_iter();
            rows.extend(text.map(|r| Line::from(rainbow(&topic[r])).bold()));
            [("e", "or a click edits"), ("any other key", "closes")]
        }
    };
    rows.push(Line::default());
    rows.extend(topic_changes(b, inner_w));
    let h = (rows.len() as u16 + 4).min(area.height.saturating_sub(2));
    let rect = centered(area, w, h);
    let block = text_box(&format!("topic of {}", b.name()), &keys);
    lift(f, rect, true);
    f.render_widget(Paragraph::new(rows).block(block), rect);
    app.info_rect = Some(rect);
}

// The edited topic on an input field, with a block cursor.
fn topic_field(text: &str, cursor: usize, w: usize) -> Vec<Line<'static>> {
    let field = Style::new().fg(t().bright).bg(t().overlay);
    let mut rows = Vec::new();
    let mut row: Vec<Span> = Vec::new();
    let mut used = 0;
    for (i, c) in text.chars().chain([' ']).enumerate() {
        let style = if i == cursor {
            field.add_modifier(Modifier::REVERSED)
        } else {
            field
        };
        let cell = Span::styled(c.to_string(), style);
        if used + cell.width() > w {
            row.push(Span::styled(" ".repeat(w - used), field));
            rows.push(Line::from(std::mem::take(&mut row)));
            used = 0;
        }
        used += cell.width();
        row.push(cell);
    }
    row.push(Span::styled(" ".repeat(w.saturating_sub(used)), field));
    rows.push(Line::from(row));
    rows
}

fn topic_changes(b: &Buffer, w: usize) -> Vec<Line<'static>> {
    let changes: Vec<&model::Line> = b.lines.iter().rev().filter(|l| l.topic).collect();
    let count = format!("{} changes", changes.len());
    let mut rows = vec![Line::from(vec![title("history"), dim(count)])];
    if changes.is_empty() {
        rows.push(Line::from(dim("no changes in the backlog").italic()));
    }
    for l in changes {
        let when = model::local(l.time)
            .map_or_else(String::new, |t| t.format("%Y-%m-%d %H:%M").to_string());
        let head = format!("{when}  ");
        let who = l.message.split_whitespace().next().unwrap_or("");
        let text_w = w.saturating_sub(head.width()).max(10);
        for (i, r) in wrap(&l.message, text_w).into_iter().enumerate() {
            let text = &l.message[r];
            let mut row = vec![if i == 0 {
                dim(head.clone())
            } else {
                Span::raw(" ".repeat(head.width()))
            }];
            match text.strip_prefix(who).filter(|_| i == 0) {
                Some(rest) => {
                    row.push(bold(who.to_string(), nick_color(who)));
                    row.push(fg(rest.to_string(), t().soft));
                }
                None => row.push(fg(text.to_string(), t().soft)),
            }
            rows.push(Line::from(row));
        }
    }
    rows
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
    let block = panel(title("settings")).title_bottom(Line::from(dim(foot)));
    let inner = block.inner(left);
    f.render_widget(block, left);
    let [tabs, _, body] = Layout::horizontal([
        Constraint::Length(12),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(inner);
    let [list, _, help] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(2),
    ])
    .areas(body);
    settings_tabs(f, app, tabs, page.tab);
    let rows = settings::rows(app, page.tab);
    // A buffer can close while the page is open.
    let sel = page.row.min(rows.len().saturating_sub(1));
    app.settings = Some(Page { row: sel, ..page });
    let height = list.height as usize;
    let skip = (sel + 1).saturating_sub(height);
    for (i, row) in rows.iter().enumerate().skip(skip).take(height) {
        settings_row(f, app, row_of(list, i - skip), row, i, i == sel);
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

fn settings_tabs(f: &mut Frame, app: &mut App, area: Rect, open: usize) {
    for (i, name) in SECTIONS.iter().enumerate().take(area.height as usize) {
        let on = i == open;
        let line = Line::from(vec![
            fg(if on { "▌ " } else { "  " }, t().accent),
            if on {
                bold(*name, t().bright)
            } else {
                fg(*name, t().soft)
            },
        ]);
        let bg = if on { t().overlay } else { t().surface };
        let r = row_of(area, i);
        f.render_widget(Paragraph::new(line).style(Style::new().bg(bg)), r);
        app.set_hits.push((r, Hit::Tab(i)));
    }
}

// One option: its label, its value and its key in the config. A click on the value changes it.
fn settings_row(f: &mut Frame, app: &mut App, r: Rect, row: &settings::Row, i: usize, on: bool) {
    let mut ui = app.ui.clone();
    let switch = |on: bool| {
        if on {
            bold("● on", t().success)
        } else {
            dim("○ off")
        }
    };
    let steps = matches!(row.value, Value::Step(..) | Value::Theme);
    let value = match (&row.value, app.editing.as_ref().filter(|_| on)) {
        (Value::Text(_) | Value::Ignore, Some(text)) => {
            bold(format!(" {text}▏"), t().bright).bg(t().overlay)
        }
        (Value::Switch(flag), _) => switch(*flag(&mut ui)),
        (Value::Panel(p), _) => switch(ui.panels.iter().any(|q| q == p)),
        (Value::Buffer(n), _) => switch(!ui.hidden_buffers.contains(n)),
        (Value::Step(show, _), _) => bold(show(&ui), t().bright),
        (Value::Theme, _) => bold(t().name.clone(), t().bright),
        (Value::Text(field), _) => chip(field(&mut ui).clone(), t().bg, t().accent),
        (Value::Ignored(_), _) => fg("× remove", t().error),
        (Value::Ignore, _) => fg("+ add", t().accent),
        (Value::Trigger, _) => switch(app.state.trigger),
    };
    let label_w = (r.width as usize).saturating_sub(18).min(34);
    let label = fit_left(&row.label, label_w);
    let pad = " ".repeat(label_w.saturating_sub(label.width()) + 1);
    let color = if on { t().bright } else { t().fg };
    let mut spans = vec![fg(format!(" {label}{pad}"), color)];
    let x = r.x + label_w as u16 + 2;
    let w = value.width() as u16;
    let mut hit = |x: u16, width: u16, h: Hit| {
        let cells = Rect { x, width, ..r }.intersection(r);
        app.set_hits.push((cells, h));
    };
    if steps {
        hit(x, 2, Hit::Step(i, -1));
        hit(x + 2 + w, 2, Hit::Step(i, 1));
        spans.extend([bold("‹ ", t().accent2), value, bold(" ›", t().accent2)]);
    } else {
        hit(x, w, Hit::Act(i));
        spans.push(value);
    }
    hit(r.x, r.width, Hit::Row(i));
    let used = width_of(&spans);
    let gap = (label_w + 24).saturating_sub(used).max(2);
    spans.push(dim(format!("{}{}", " ".repeat(gap), row.key)));
    let bg = if on { t().overlay } else { t().surface };
    let line = Paragraph::new(Line::from(spans)).style(Style::new().bg(bg));
    f.render_widget(line, r);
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
                bold(format!("{k:<16}"), t().accent),
                fg(*what, t().fg),
            ])
        })
        .collect();
    Paragraph::new(rows).block(panel(title("keys")))
}
