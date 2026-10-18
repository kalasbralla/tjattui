# Image preview in the sidebar

Date: 2026-10-15

## Goal

Show the newest image link of the open buffer as a picture in a preview panel in the right
column. kitty shows the true image. Other terminals show halfblocks.

## Decisions

- Only direct images. A link is an image if the server sends `Content-Type: image/*`. There is no
  `og:image` lookup for web pages.
- Automatic download. Each image link in the open buffer is downloaded when it is seen. Links in
  other buffers are not downloaded until the buffer is opened.
- Sidebar only. Inline images in the chat are not part of this work. They can use the same
  download and cache code later.

## Dependencies

- `ratatui-image` 11.1.0 (needs `ratatui ^0.30.1`), `default-features = false`, features
  `crossterm` and `image-defaults`. This removes the `chafa-dyn` feature, so the build needs no C
  library.
- `image` 0.25, the same version that `ratatui-image` uses, for `DynamicImage` and the decoder.
- `reqwest` 0.13 with `default-features = false` and `rustls-no-provider`. The default `rustls`
  feature selects aws-lc-rs. tjattui uses ring, so `main` installs
  `rustls::crypto::ring::default_provider()` before the first client is made
  (reqwest `src/async_impl/client.rs`, `default_rustls_crypto_provider`).

## Components

### `src/preview.rs`

- `fetch(url) -> Result<Option<DynamicImage>>`: one GET with a 10 s timeout. If the content type
  is not `image/*`, it returns `Ok(None)` and does not read the body. It stops with an error if
  the body is more than 8 MB. Decoding and the downscale to a maximum of 512 px run in
  `spawn_blocking`.
- `spawn(client, url, tx)`: starts `fetch` in a tokio task and sends `(url, result)` on `tx`.
- `Preview` enum: `Loading`, `NotImage`, `Failed`, `Ready(StatefulProtocol)`.
- `Cache`: a map from URL to `Preview` and the order of insertion. It holds at most 32 `Ready`
  entries. When a new image is ready and the limit is reached, the oldest `Ready` entry becomes
  `Failed`, so it is not downloaded again.
- `is_image(content_type)`: true for `image/*`, case-insensitive, with parameters ignored.

### `App`

- New fields: the `Picker`, the `Cache` and the sender for image results.
- `request_previews()`: of the 10 newest URLs of the open buffer, takes the URLs that are not in
  the cache (`preview::wanted`). It sets them to `Loading` and calls `preview::spawn`. Older
  links are not downloaded. It runs after a buffer change and after
  each relay message.
- `on_image(url, result)`: puts the result into the cache. A `Ready` entry gets
  `picker.new_resize_protocol(image)`.
- `preview::newest_ready(buffer, cache)`: the newest URL in the open buffer whose cache entry
  is `Ready`. The UI uses it to select the image.

### `main.rs`

- Installs the ring provider.
- After `ratatui::init()` and before `EventStream::new()`, runs `Picker::from_query_stdio()`. If
  that fails, it uses `Picker::halfblocks()`. This order is in the `ratatui-image` docs
  (`src/picker.rs`, `from_query_stdio`).
- A new channel for image results and a new branch in `tokio::select!` that calls
  `app.on_image`.

### `ui.rs`

- If the side panels are shown and `preview_url()` gives a URL, the right column is nicks 35%,
  links fill, preview 16 rows. If not, the layout does not change.
- The preview panel is a `panel` with the title `preview` and a `StatefulImage` with
  `Resize::Fit` in the inner area.

## Clear

`ratatui-image` uses kitty unicode placeholders (`src/protocol/kitty.rs`, line 211). When the
cells are overwritten, kitty removes the image. Buffer switch, F2, F4 and the settings page need
no clear code.

## Errors

- `NotImage` and `Failed` are not shown. A URL that failed is not tried again in that session.
- A failed terminal query gives halfblocks. It does not stop the client.

## Tests

The build sandbox has no network. Unit tests in `preview.rs`:

- `is_image` with `image/png`, `IMAGE/JPEG; charset=x`, `text/html` and an empty value.
- `Cache` keeps at most 32 `Ready` entries and changes the oldest to `Failed`.
- `wanted`: of the 10 newest URLs, the ones not in the cache, from newest to oldest, with no
  duplicates.
- `newest_ready` skips `Loading`, `NotImage` and `Failed` entries.

Live test in kitty with `XDG_CONFIG_HOME` set to a copy of the config: post a PNG link in a test
channel and look at the panel.
