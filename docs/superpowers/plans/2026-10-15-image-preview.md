# Image preview Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show the newest image link of the open buffer in a preview panel in the right column.

**Architecture:** `src/preview.rs` downloads and decodes images in tokio tasks and holds a cache
keyed by URL. `App` asks for previews when the buffer or its lines change. `ui.rs` adds a third
panel under the links panel when an image is ready.

**Tech Stack:** Rust 2024, ratatui 0.30, ratatui-image 11.1, image 0.25, reqwest 0.13 (rustls on
ring), tokio.

## Global Constraints

- Spec: `docs/superpowers/specs/2026-10-15-image-preview-design.md`.
- `ratatui-image` with `default-features = false`, features `crossterm`, `image-defaults`.
- `reqwest` with `default-features = false`, feature `rustls-no-provider`. Install the ring
  provider before the client is built.
- 10 s timeout, 8 MB body limit, downscale to 512 px, 32 `Ready` images, 10 URLs per buffer.
- Run cargo through `nix develop -c`. `nix flake check` is the gate.
- Do not commit. The operator decides when to commit.

---

### Task 1: `src/preview.rs` with tests

**Files:**
- Modify: `Cargo.toml` (dependencies)
- Create: `src/preview.rs`
- Modify: `src/main.rs` (`mod preview;`)

**Interfaces:**
- Produces: `Preview { Loading, NotImage, Failed, Ready(StatefulProtocol) }`, `Cache` with
  `contains(&str) -> bool`, `get(&str) -> Option<&Preview>`,
  `get_mut(&str) -> Option<&mut Preview>`, `insert(String, Preview)`;
  `is_image(&str) -> bool`; `wanted(&Buffer, &Cache) -> Vec<String>`;
  `newest_ready<'a>(&'a Buffer, &Cache) -> Option<&'a str>`;
  `type Fetched = (String, anyhow::Result<Option<DynamicImage>>)`;
  `spawn(reqwest::Client, String, UnboundedSender<Fetched>)`.

- [ ] **Step 1: Add the dependencies to `Cargo.toml`**

```toml
image = { version = "0.25", default-features = false }
ratatui-image = { version = "11.1", default-features = false, features = ["crossterm", "image-defaults"] }
reqwest = { version = "0.13", default-features = false, features = ["rustls-no-provider"] }
```

- [ ] **Step 2: Write `src/preview.rs`** with the code in the spec section "Components" and the
  tests in the spec section "Tests". The tests make `Ready` entries with
  `Picker::halfblocks().new_resize_protocol(DynamicImage::new_rgba8(1, 1))`.

- [ ] **Step 3: Run the tests**

Run: `nix develop -c cargo test preview`
Expected: all `preview::tests` pass.

### Task 2: Connect `App`, `main.rs` and `ui.rs`

**Files:**
- Modify: `src/app.rs` (fields, `new`, `select`, `on_relay`, new `request_previews`, `on_image`)
- Modify: `src/main.rs` (provider, client, picker, channel, `select!` branch)
- Modify: `src/ui.rs` (right column layout, `draw_preview`)

**Interfaces:**
- Consumes: everything from Task 1.
- Produces: `App::new(cmd, ui, config_path, picker, http, images)`,
  `App::on_image(&mut self, url: String, res: anyhow::Result<Option<DynamicImage>>)`,
  `pub previews: Cache` on `App`.

- [ ] **Step 1: `App`.** Add `pub previews: Cache`, `picker: Picker`, `http: reqwest::Client`,
  `images: UnboundedSender<Fetched>`. `request_previews` calls `preview::wanted`, inserts
  `Loading`, and calls `preview::spawn`. Call it at the end of `select` and after each
  `Event::Message`. `on_image` maps `Ok(Some)` to `Ready(picker.new_resize_protocol(img))`,
  `Ok(None)` to `NotImage` and `Err` to `Failed`.

- [ ] **Step 2: `main.rs`.** Install `rustls::crypto::ring::default_provider()`. Build the
  `reqwest::Client` with a 10 s timeout before `ratatui::init()`. After `ratatui::init()` and
  before `EventStream::new()`, make the picker with `Picker::from_query_stdio()` and use
  `Picker::halfblocks()` if it fails. Add `Some((url, res)) = img_rx.recv() => app.on_image(url, res)`.

- [ ] **Step 3: `ui.rs`.** If `newest_ready` gives a URL, split the right column into nicks 35%,
  links fill, preview 16 rows. Else keep the old split. `draw_preview` draws `panel(title("preview"))`
  and a `StatefulImage::default()` (its default is `Resize::Fit(None)`) in the inner area.

- [ ] **Step 4: Gate**

Run: `nix develop -c cargo clippy --all-targets` and `nix flake check`
Expected: no warnings, all checks passed.

- [ ] **Step 5: Live test** in kitty with `XDG_CONFIG_HOME` set to a copy of the config. Post a
  PNG link in a test buffer and look at the panel.
