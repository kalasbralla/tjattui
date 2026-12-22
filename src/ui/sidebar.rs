use super::*;

// The panels of [ui] panels, top to bottom. Each one has a close button, a title to drag it to
// another place, and an edge under it to drag for its height.
pub(super) fn draw_sidebar(f: &mut Frame, app: &mut App, area: Rect) {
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

pub struct Stats {
    pub msgs: usize,
    pub active: usize,
    pub links: usize,
    pub rate: Vec<u64>,
}

pub(super) const BUCKET: i64 = 5 * 60;
pub(super) const BUCKETS: usize = 36;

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

pub(super) fn draw_stats(f: &mut Frame, b: &Buffer, area: Rect) {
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

pub(super) fn draw_side_stats(f: &mut Frame, b: &Buffer, area: Rect) {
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
pub(super) fn image_items(app: &App, nick: Option<&str>) -> Vec<(String, String, i64)> {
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

pub(super) fn draw_gallery(f: &mut Frame, app: &mut App, area: Rect) {
    draw_images(f, app, area, None, "images");
}

// The wheel over a panel scrolls it. Returns how many items it skips, at most len - 1.
pub(super) fn scroll_of(app: &mut App, key: &str, area: Rect, len: usize) -> usize {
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

pub(super) fn skipped(skip: usize) -> Span<'static> {
    if skip > 0 {
        Span::styled(format!("↑{skip} "), Style::new().fg(t().warning))
    } else {
        Span::raw("")
    }
}

// The images packed side by side, each with the cells of its small copy and a caption row. The
// small copy has its own protocol, so the grid never resizes the image of the chat.
pub(super) fn draw_images(f: &mut Frame, app: &mut App, area: Rect, nick: Option<&str>, key: &str) {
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

// The nicks in groups by their mode. Returns the area and the name of each nick row.
pub(super) fn draw_nicks(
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
pub(super) fn draw_mentions(f: &mut Frame, app: &mut App, area: Rect) {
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

pub(super) fn compact_count(n: u64) -> String {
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
pub(super) fn card_meta(c: &Card) -> Vec<String> {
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
pub(super) fn draw_links(f: &mut Frame, app: &mut App, area: Rect) {
    let filter = app.nick_filter.clone();
    draw_link_cards(f, app, area, filter.as_deref(), true, "links");
}

pub(super) fn draw_link_cards(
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
    let mut seen: HashSet<&str> = HashSet::new();
    for l in b.lines.iter().rev().filter(|l| {
        filter.is_none_or(|f| l.nick.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(f)))
    }) {
        for r in l.urls.iter().rev() {
            let url = &l.message[r.clone()];
            // An image is in the images panel.
            if matches!(app.previews.get(url), Some(Preview::Image(_))) {
                continue;
            }
            if seen.insert(url) {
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
