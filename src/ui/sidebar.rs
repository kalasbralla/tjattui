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
            "images" => draw_images(f, app, *a, None, "images"),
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
    let [a, b, c, d, rate] = Layout::horizontal([
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Length(16),
        Constraint::Fill(1),
    ])
    .spacing(1)
    .areas(area);
    for ((name, value, color), area) in tiles.into_iter().zip([a, b, c, d]) {
        let p = Paragraph::new(bold(value.to_string(), color)).block(panel(title(name)));
        f.render_widget(p, area);
    }
    let inner = framed(f, rate, title("messages / 5m, last 3h"));
    draw_rate(f, inner, &s.rate);
}

// The messages of each 5 minutes, the newest at the right.
fn draw_rate(f: &mut Frame, area: Rect, rate: &[u64]) {
    let skip = rate.len().saturating_sub(area.width as usize);
    let line = Sparkline::default()
        .data(&rate[skip..])
        .style(Style::new().fg(t().success));
    f.render_widget(line, area);
}

pub(super) fn draw_side_stats(f: &mut Frame, b: &Buffer, area: Rect) {
    let s = stats(b, Local::now().timestamp());
    let inner = framed(f, area, ititle(crate::icons::stats(), "stats"));
    let cell = |value: usize, name: &str, color: Color| {
        let v = value.to_string();
        let pad = 12usize.saturating_sub(v.len() + 1 + name.len());
        [
            bold(v, color),
            dim(format!(" {name}")),
            Span::raw(" ".repeat(pad)),
        ]
    };
    let rows = [
        [
            cell(b.nicks.len(), "nicks", t().accent),
            cell(s.msgs, "msgs 1h", t().success),
        ],
        [
            cell(s.active, "active 1h", t().warning),
            cell(s.links, "links", t().accent2),
        ],
    ];
    let rows: Vec<Line> = rows.into_iter().map(|r| Line::from(r.concat())).collect();
    let [numbers, spark] =
        Layout::vertical([Constraint::Length(2), Constraint::Fill(1)]).areas(inner);
    f.render_widget(Paragraph::new(rows), numbers);
    draw_rate(f, spark, &s.rate);
}

// The images of the buffer, newest first, and only those of nick when it is set.
pub(super) fn image_items(app: &App, nick: Option<&str>) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let Some(b) = app.buffer() else {
        return items;
    };
    let mine = b.lines.iter().rev();
    for url in mine
        .filter(|l| nick.is_none_or(|n| l.by(n)))
        .flat_map(|l| l.links().rev())
    {
        if matches!(app.previews.get(url), Some(Preview::Image(_)))
            && !items.iter().any(|u| u == url)
        {
            items.push(url.to_string());
        }
    }
    items
}

// The wheel over a panel scrolls it. Returns how many items it skips.
pub(super) fn scroll_of(app: &mut App, key: &str, area: Rect, len: usize) -> usize {
    app.scroll_rects.push((area, key.to_string()));
    let skip = skip_of(app, key, len);
    app.panel_scroll.insert(key.to_string(), skip);
    skip
}

// At most len - 1, so the last item stays on the screen.
fn skip_of(app: &App, key: &str, len: usize) -> usize {
    let skip = app.panel_scroll.get(key).copied().unwrap_or(0);
    skip.min(len.saturating_sub(1))
}

// Says in the title row of a panel how many items the wheel skips.
fn skip_mark(f: &mut Frame, area: Rect, skip: usize) {
    if skip > 0 {
        let r = Rect {
            x: area.right().saturating_sub(10),
            width: 5,
            height: 1,
            ..area
        };
        f.render_widget(skipped(skip), r);
    }
}

pub(super) fn skipped(skip: usize) -> Span<'static> {
    if skip > 0 {
        fg(format!("↑{skip} "), t().warning)
    } else {
        Span::raw("")
    }
}

// The images packed side by side, each with the cells of its small copy and a caption row. The
// small copy has its own protocol, so the grid never resizes the image of the chat.
pub(super) fn draw_images(f: &mut Frame, app: &mut App, area: Rect, nick: Option<&str>, key: &str) {
    let items = image_items(app, nick);
    let skip = scroll_of(app, key, area, items.len());
    let name = if key == "gallery" { key } else { "images" };
    let name = Line::from(vec![
        ititle(crate::icons::image(), name),
        dim(format!("{} ", items.len())),
        skipped(skip),
    ]);
    let inner = framed(f, area, name);
    if items.is_empty() {
        f.render_widget(Line::from(dim("no images yet").italic()), inner);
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
    let mut urls: Vec<String> = items.into_iter().skip(skip).collect();
    // The first tile tells the height of a row, and so how many tiles fit.
    app.tiles(&urls[..urls.len().min(1)], w);
    let first = urls.first().and_then(|u| app.previews.get(u)?.mini());
    let h = first.map_or(w as usize / 2, |m| m.rows).max(1);
    urls.truncate((inner.height as usize / h + 1) * per_row as usize);
    app.tiles(&urls, w);
    let (mut i, mut y) = (0u16, inner.y);
    for url in urls {
        let Some(m) = app.previews.get_mut(&url).and_then(Preview::mini_mut) else {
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
        image(f, slot, &mut m.proto);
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
    let name = Line::from(vec![
        ititle(crate::icons::users(), "nicks"),
        dim(format!("{} ", b.nicks.len())),
    ]);
    let inner = framed(f, area, name);
    let group = |p: &str| match p.chars().next() {
        Some('~' | '&' | '@') => ("operators", t().success),
        Some('%') => ("half-ops", t().accent),
        Some('+') => ("voiced", t().warning),
        _ => ("users", t().dim),
    };
    let mut hits = Vec::new();
    let mut y = 0;
    let mut last = "";
    for n in b.nicks.iter().skip(skip) {
        let (name, color) = group(&n.prefix);
        if name != last {
            if y >= inner.height as usize {
                break;
            }
            let same = b.nicks.iter().filter(|m| group(&m.prefix).0 == name);
            let header = Line::from(vec![
                bold(format!("{name} "), color),
                dim(same.count().to_string()),
            ]);
            y += usize::from(!last.is_empty() && y + 1 < inner.height as usize);
            f.render_widget(header, row_of(inner, y));
            y += 1;
            last = name;
        }
        if y >= inner.height as usize {
            break;
        }
        let r = row_of(inner, y);
        let sign = n.prefix.chars().next().unwrap_or(' ');
        let mut line = Line::from(vec![
            bold(format!("{sign} "), color),
            fg(
                fit_left(&n.name, (inner.width as usize).saturating_sub(2)),
                if n.away { t().dim } else { nick_color(&n.name) },
            ),
        ]);
        if filter.is_some_and(|f| f.eq_ignore_ascii_case(&n.name)) {
            line = line.style(Style::new().bg(t().overlay).bold());
        }
        f.render_widget(line, r);
        hits.push((r, n.name.clone()));
        y += 1;
    }
    hits
}

// Each line that mentions you, from each buffer, newest first, as the mentions view of tjatt.
// A click opens its buffer.
pub(super) fn draw_mentions(f: &mut Frame, app: &mut App, area: Rect) {
    let here = |b: &&Buffer| {
        !app.ui.mentions_here || app.current.as_ref().is_none_or(|c| *c == b.full_name)
    };
    let mut all: Vec<(&Buffer, &model::Line)> = app
        .shown()
        .filter(here)
        .flat_map(|b| b.lines.iter().map(move |l| (b, l)))
        .filter(|(_, l)| l.highlight)
        .collect();
    all.sort_by_key(|(_, l)| std::cmp::Reverse(l.time));
    let count = all.len();
    let name = Line::from(vec![
        ititle(crate::icons::at(), "mentions"),
        dim(format!("{count} ")),
    ]);
    let inner = framed(f, area, name);
    if all.is_empty() {
        f.render_widget(Line::from(dim("no one mentioned you").italic()), inner);
        return;
    }
    let now = Local::now().timestamp();
    let skip = skip_of(app, "mentions", count);
    let mut hits = Vec::new();
    // Two rows each, and an empty one between them.
    let fit = (inner.height as usize + 1) / 3;
    for (i, (b, l)) in all.into_iter().skip(skip).take(fit).enumerate() {
        // The buffer shows only when it is not the open one, and your nick at the start goes.
        let mut head = Vec::new();
        if Some(&b.full_name) != app.current.as_ref() {
            head.push(bold(format!("{} ", b.name()), t().accent2));
        }
        let nick = l.nick.as_deref().unwrap_or_default();
        head.extend([
            fg(nick, nick_color(nick)),
            dim(format!(" · {}", age(now - l.time))),
        ]);
        let text = fit_left(model::strip_me(&l.message, &b.me), inner.width as usize);
        let rows = vec![Line::from(head), Line::from(fg(text, t().fg))];
        let r = Rect {
            height: 2,
            ..row_of(inner, i * 3)
        };
        f.render_widget(Paragraph::new(rows), r);
        hits.push((r, b.full_name.clone()));
    }
    app.buffer_hits.extend(hits);
    scroll_of(app, "mentions", area, count);
    skip_mark(f, area, skip);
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

// The host and the path of a link, without its scheme and www.
pub(super) fn split_url(url: &str) -> (&str, &str) {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.split_at(rest.find('/').unwrap_or(rest.len()))
}

// The card of a link, and the columns and rows of its small image.
pub(super) fn card_of<'a>(app: &'a App, url: &str) -> (Option<&'a Card>, Option<(u16, usize)>) {
    match app.previews.get(url) {
        Some(p @ Preview::Card(c)) => (Some(&c.card), p.mini().map(|m| (m.cols, m.rows))),
        _ => (None, None),
    }
}

// Each link as a small card, newest first, with the small copy of its image at the right. A click
// opens its details.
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
    let name = match filter {
        Some(n) if clear_hint => Line::from(vec![
            title("links of"),
            bold(format!("{n} "), nick_color(n)),
            dim("Esc all "),
        ]),
        _ => Line::from(ititle(crate::icons::link(), "links")),
    };
    let inner = framed(f, area, name);
    let mut links: Vec<(String, String, i64)> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mine = b.lines.iter().rev();
    for l in mine.filter(|l| filter.is_none_or(|n| l.by(n))) {
        for url in l.links().rev() {
            // An image is in the images panel.
            let image = matches!(app.previews.get(url), Some(Preview::Image(_)));
            if !image && seen.insert(url) {
                links.push((url.to_string(), l.nick.clone().unwrap_or_default(), l.time));
            }
        }
    }
    let skip = scroll_of(app, key, area, links.len());
    skip_mark(f, area, skip);
    let mut y = inner.y;
    for (url, who, time) in links.into_iter().skip(skip) {
        // A narrow panel keeps its columns for the text.
        let (_, small) = card_of(app, &url);
        let small = small.filter(|(c, _)| inner.width >= c + 1 + 18);
        let gap = small.map_or(0, |(c, _)| c + 1);
        let rows = link_card(
            app,
            &url,
            &who,
            time,
            inner.width.saturating_sub(gap).into(),
        );
        let height = (rows.len() as u16).max(small.map_or(0, |(_, r)| r as u16));
        if y + height > inner.bottom() {
            break;
        }
        let r = Rect { y, height, ..inner };
        let text_area = Rect {
            width: r.width.saturating_sub(gap),
            ..r
        };
        f.render_widget(Paragraph::new(rows), text_area);
        if let Some((cols, rows)) = small
            && let Some(m) = app.previews.get_mut(&url).and_then(Preview::mini_mut)
        {
            let slot = Rect {
                x: r.right() - cols,
                width: cols,
                height: rows as u16,
                ..r
            };
            image(f, slot, &mut m.proto);
        }
        // A click opens the popup of the link, a hint label opens the link.
        app.spots.push((r.x, r.y, Target::Url(url.clone())));
        app.hits.push((r, Target::Info(url)));
        y += height + 1;
    }
    if y == inner.y {
        let what = if filter.is_some() {
            "no links"
        } else {
            "no links yet"
        };
        f.render_widget(Line::from(dim(what).italic()), inner);
    }
}

// The rows of one card, at most 3: the title, then the site, who and when, then the facts if the
// title takes one row. The text starts in the same column in each card.
fn link_card(app: &App, url: &str, who: &str, time: i64, w: usize) -> Vec<Line<'static>> {
    let (card, _) = card_of(app, url);
    let (host, path) = split_url(url);
    let icon = format!(
        "{} ",
        crate::icons::site(url, card.is_some_and(|c| c.video))
    );
    let indent = " ".repeat(icon.width());
    let w = w.saturating_sub(icon.width()).max(1);
    let (name, style) = match card {
        Some(c) => (c.title.as_str(), Style::new().fg(t().fg).bold()),
        None => (
            if path.len() > 1 { path } else { host },
            Style::new().fg(t().accent).underlined(),
        ),
    };
    let mut rows = Vec::new();
    for (i, r) in wrap(name, w).into_iter().take(2).enumerate() {
        let text = match i {
            0 => name[r].to_string(),
            _ => fit_left(&name[r.start..], w),
        };
        let first = if i == 0 { &icon } else { &indent };
        rows.push(Line::from(vec![
            fg(first.clone(), t().accent),
            Span::styled(text, style),
        ]));
    }
    // The age always shows. A long site is cut, and a nick with no room for it stays out.
    let site = card.map_or(host, |c| c.site.as_str());
    let old = age(Local::now().timestamp() - time);
    let room = w.saturating_sub(old.width() + 3);
    let nick = if who.width() + 3 + site.width().min(6) <= room {
        who
    } else {
        ""
    };
    let used = if nick.is_empty() { 0 } else { nick.width() + 3 };
    let mut meta = vec![
        Span::raw(indent.clone()),
        fg(fit_left(site, room.saturating_sub(used)), t().accent2),
    ];
    if !nick.is_empty() {
        meta.extend([dim(" · "), fg(nick.to_string(), nick_color(who))]);
    }
    meta.push(dim(format!(" · {old}")));
    rows.push(Line::from(meta));
    if let Some(c) = card.filter(|_| rows.len() < 3) {
        let facts = card_meta(c).join(" · ");
        let facts = if facts.is_empty() { &c.text } else { &facts };
        if !facts.is_empty() {
            rows.push(Line::from(dim(format!("{indent}{}", fit_left(facts, w)))));
        }
    }
    rows
}

pub fn age(secs: i64) -> String {
    match secs.max(0) {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m", s / 60),
        s if s < 86400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}
