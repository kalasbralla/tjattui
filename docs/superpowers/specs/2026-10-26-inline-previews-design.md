# Inline link and image previews

Date: 2026-10-26

## Goal

Show a preview under each chat message that has a link. A web page gets a small card (a
simplified SERP). An image gets a thumbnail. The previews replace the title lines of the channel
bot of the channel, which is now in `ignored_nicks`. The previews work in minimal mode.

## Decisions

- Inline in the chat only. The sidebar preview panel is removed. The sidebar links panel stays.
- A card has 3 rows: site, title and one row of text.
- A thumbnail is at most 160 px. It gets the rows that it fills in a 24 x 6 cell area, from
  `Picker::font_size()`. kitty shows the real image. Other terminals show
  halfblocks.
- The HTML is read by a small scanner in `preview.rs`. No HTML crate is added.
- Of the open buffer, the 30 newest URLs and the URLs on the screen are downloaded. The main loop
  requests them after each draw.
- YouTube links use the oEmbed API (`https://www.youtube.com/oembed`). The page has no og tags for
  a client with no consent cookie. The card is `YouTube`, the title and the channel.
- The client sends `User-Agent: tjattui/<version>`. Wikimedia sites answer 403 without one.
- A card drops the text when it is the same as the title.

## Components

### `src/preview.rs`

- `fetch(url)` returns `Result<Fetch>` with `Fetch::Image(DynamicImage)`, `Fetch::Card(Card)` or
  `Fetch::Other`. One GET with the 10 s timeout of the client.
  - `image/*`: read at most 8 MB, decode and downscale to a maximum of 160 px in
    `spawn_blocking`.
  - `text/html`: read at most 512 KB, then `parse_card`.
  - Each other type: `Fetch::Other`, and the body is not read.
- `Card { site, title, text }`, all `String`.
- `parse_card(html, url) -> Option<Card>`:
  - It finds the `<meta>` tags and reads `property` or `name`, and `content`, with single or
    double quotes, case-insensitive.
  - site: `og:site_name`, else the host of the URL without `www.`.
  - title: `og:title`, else the text of `<title>`, else `twitter:title`.
  - text: `og:description`, else `description`, else `twitter:description`. It can be empty.
  - It decodes `&amp; &lt; &gt; &quot; &#39; &apos; &nbsp;`, `&#N;` and `&#xN;`, and changes each
    whitespace run to one space.
  - With no title, it returns `None` and the URL gets no card.
- `Preview`: `Loading`, `Failed`, `Skip` (no preview for this type), `Card(Card)`,
  `Image(Box<StatefulProtocol>)`.
- `Cache`: max 32 `Image` entries as before. The oldest becomes `Failed`. Cards have no limit.
- `wanted`: the 30 newest unique URLs of the buffer that are not in the cache.
- `newest_ready` is removed.

### `App`

- `on_image` becomes `on_preview(url, Result<Fetch>)`. `Image` gets
  `picker.new_resize_protocol(img)`.

### `ui.rs`

- `chat_rows` adds the preview rows after the rows of a line, for each URL of the line that has
  a `Card` or `Image` in the cache, in the order of the URLs.
  - Card: 3 rows. Each row has the gutter, a `|` bar in `subtle`, and the value cut to the width
    with `fit_left`. Site in `muted`, title in `fg` bold, text in `subtle`. An empty text gives
    no row.
  - Image: 6 rows with the gutter and the bar, and an image slot.
- `chat_rows` returns the rows, the scroll, and the image slots as `(row, url)`. The row is the
  first row of the slot on the screen.
- `draw_chat` draws a `StatefulImage` with `Resize::Fit` in each slot whose 6 rows are all on the
  screen, with x after the gutter and the bar, and width at most 24 columns.
- `draw_preview` and the third sidebar area are removed.

## Clear

kitty uses unicode placeholders (spec of 2026-10-15). An image that scrolls away is overwritten
by text, and kitty removes it. No clear code.

## Errors

`Loading`, `Failed` and `Skip` show no rows. A failed URL is not tried again in that session.

## Tests

The build sandbox has no network. Unit tests:

- `parse_card`: og tags, `<title>` fallback, the domain as site, entities, single quotes, no
  title gives `None`.
- `chat_rows`: a line with a card URL gives 3 extra rows. A line with an image URL gives 6 rows
  and one slot at the correct row.
- `wanted` takes 30 URLs.
- The `Cache` test stays.

Live test in kitty with `XDG_CONFIG_HOME` set to a copy of the config: a channel with an image
link and a news link.
