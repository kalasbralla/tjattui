use super::*;
use std::borrow::Cow;

// A text in a color, in bold, and in the dim color of side notes.
pub(super) fn fg<'a>(s: impl Into<Cow<'a, str>>, c: Color) -> Span<'a> {
    Span::styled(s, Style::new().fg(c))
}

pub(super) fn bold<'a>(s: impl Into<Cow<'a, str>>, c: Color) -> Span<'a> {
    fg(s, c).bold()
}

pub(super) fn dim<'a>(s: impl Into<Cow<'a, str>>) -> Span<'a> {
    fg(s, t().dim)
}

// A panel has a rounded box. In the sidebar it is a section of one box: it has no bottom, and
// draw_sidebar turns the top corners of the later sections into joints and draws the bottom.
pub(super) fn panel<'a>(title: impl Into<Line<'a>>) -> Block<'a> {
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

pub(super) fn width_of(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

// Draws a panel and returns the area inside it.
pub(super) fn framed<'a>(f: &mut Frame, area: Rect, title: impl Into<Line<'a>>) -> Rect {
    let block = panel(title);
    let inner = block.inner(area);
    f.render_widget(block, area);
    inner
}

// The box of a popup.
pub(super) fn popup<'a>(title: impl Into<Line<'a>>) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(t().accent2))
        .title(title)
        .style(Style::new().bg(t().surface).fg(t().fg))
}

// The keys of a page or a popup and what they do, for its bottom edge.
pub(super) fn key_row(keys: &[(&'static str, &str)]) -> Line<'static> {
    let mut row = vec![Span::raw(" ")];
    for (i, (key, what)) in keys.iter().enumerate() {
        let gap = if i + 1 < keys.len() { "  " } else { " " };
        row.push(chip(*key, t().accent, t().overlay));
        row.push(dim(format!(" {what}{gap}")));
    }
    Line::from(row)
}

// The row of an area with this index.
pub(super) fn row_of(area: Rect, i: usize) -> Rect {
    Rect {
        y: area.y + i as u16,
        height: 1,
        ..area
    }
}

// Draws an image and keeps its place, as a popup has to blank it (lift).
pub(super) fn image(f: &mut Frame, slot: Rect, proto: &mut StatefulProtocol) {
    f.render_stateful_widget(StatefulImage::default(), slot, proto);
    DRAWN.with_borrow_mut(|d| d.push(slot));
}

// The count of the mentions of a buffer, else of its unread messages.
pub(super) fn badge(b: &Buffer) -> Span<'static> {
    if b.highlights > 0 {
        chip(b.highlights.to_string(), t().bg, t().warning)
    } else if b.unread > 0 {
        chip(b.unread.to_string(), t().fg, t().overlay)
    } else {
        Span::raw("")
    }
}

// What the mode of a nick makes it, and its color. None when the nick is not in the buffer.
pub(super) fn mode(b: &Buffer, nick: &str, plain: &'static str) -> Option<(&'static str, Color)> {
    b.nick(nick).map(|n| match n.prefix.chars().next() {
        Some('~' | '&' | '@') => ("operator", t().success),
        Some('%') => ("half-op", t().accent),
        Some('+') => ("voiced", t().warning),
        _ => (plain, t().soft),
    })
}

pub(super) fn away(b: &Buffer, nick: &str) -> &'static str {
    if b.nick(nick).is_some_and(|n| n.away) {
        ", away"
    } else {
        ""
    }
}

// The row with the account of a nick, when it is logged in.
pub(super) fn account(b: &Buffer, nick: &str, w: usize) -> Option<Line<'static>> {
    let n = b.nick(nick).filter(|n| !n.account.is_empty())?;
    let name = fit_left(&n.account, w.saturating_sub(8));
    Some(Line::from(vec![dim("account "), fg(name, t().soft)]))
}

pub(super) fn title(s: &str) -> Span<'static> {
    bold(format!(" {s} "), t().accent)
}

// A title with an icon before it.
pub(super) fn ititle(icon: &str, s: &str) -> Span<'static> {
    bold(format!(" {icon} {s} "), t().accent)
}

// A rounded chip: with Nerd Fonts its ends are half circles, which round_caps colors.
pub(super) fn chip(s: impl Into<String>, fg: Color, bg: Color) -> Span<'static> {
    let (l, r) = caps();
    Span::styled(
        format!("{l}{}{r}", s.into()),
        Style::new().fg(fg).bg(bg).bold(),
    )
}

pub(super) fn caps() -> (&'static str, &'static str) {
    if crate::icons::nerd() {
        (CAP_L, CAP_R)
    } else {
        (" ", " ")
    }
}

// Powerline extra glyphs of Nerd Fonts: left and right half circle.
pub(super) const CAP_L: &str = "\u{e0b6}";
pub(super) const CAP_R: &str = "\u{e0b4}";

// A tab: the active one has the color of the page under it.
pub(super) fn tab(label: &str, active: bool) -> Span<'static> {
    let (l, r) = caps();
    let style = if active {
        Style::new().fg(t().accent).bg(t().bg).bold()
    } else {
        Style::new().fg(t().soft).bg(t().overlay)
    };
    Span::styled(format!("{l}{label}{r}"), style)
}

// The ends of each chip get the color of the chip in front and of the cell next to them behind.
pub(super) fn round_caps(f: &mut Frame) {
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
pub(super) fn gradient(s: &str, a: Color, b: Color) -> Vec<Span<'static>> {
    let n = graphemes(s).count().max(2) - 1;
    graphemes(s)
        .enumerate()
        .map(|(i, (g, _))| {
            let k = 1.0 - i as f32 / n as f32;
            bold(g.to_string(), theme::mix(a, b, k))
        })
        .collect()
}

// The colors of a rainbow of the theme, from its accents only, so the header never looks like a
// nick.
pub(super) fn rainbow_stops() -> Vec<Color> {
    vec![t().accent, t().accent2, t().success, t().accent]
}

// The characters as the terminal shows them, with their cells. An emoji such as a heart with
// U+FE0F or a family with joiners has several chars, and its width is not their sum.
pub(super) fn graphemes(s: &str) -> impl Iterator<Item = (&str, usize)> {
    s.graphemes(true).map(|g| (g, g.width()))
}

// Each character a step of the rainbow, one pass over the text.
pub(super) fn rainbow(s: &str) -> Vec<Span<'static>> {
    let stops = rainbow_stops();
    let n = graphemes(s).count().max(2) - 1;
    graphemes(s)
        .enumerate()
        .map(|(i, (g, _))| {
            let p = i as f32 / n as f32 * (stops.len() - 1) as f32;
            let k = p.floor() as usize;
            let next = stops[(k + 1).min(stops.len() - 1)];
            let col = theme::mix(next, stops[k], p - k as f32);
            fg(g.to_string(), col)
        })
        .collect()
}

pub(super) fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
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

// A row of one block glyph in color c on the chat background, as an edge or a padding.
pub(super) fn half(f: &mut Frame, area: Rect, glyph: &str, c: Color) {
    if area.height == 0 {
        return;
    }
    let row = glyph.repeat(area.width as usize);
    f.buffer_mut()
        .set_string(area.x, area.y, row, Style::new().fg(c).bg(t().bg));
}

// A dotted grip in the middle of an edge that a drag moves.
pub(super) fn grip(f: &mut Frame, app: &mut App, edge: Rect, d: Drag) {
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
pub(super) fn closer(f: &mut Frame, app: &mut App, area: Rect, name: &str) {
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

// The spans cut to w cells.
pub(super) fn fit_spans(spans: Vec<Span<'static>>, w: usize) -> Vec<Span<'static>> {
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
