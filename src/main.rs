mod app;
mod config;
mod daily;
mod emoji;
mod icons;
mod model;
mod preview;
mod profile;
mod proto;
mod react;
mod relay;
mod settings;
mod setup;
mod term;
mod theme;
mod tls;
mod ui;
mod video;

use std::time::Duration;

use anyhow::Result;
use futures_util::StreamExt;
use ratatui::crossterm::event::{
    DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture, Event as TermEvent, EventStream,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui_image::picker::Picker;
use ratatui_image::picker::cap_parser::QueryStdioOptions;
use tokio::sync::mpsc::unbounded_channel;

use crate::app::App;

const USAGE: &str = "Usage: tjattui [setup | --help | --version]";

const HELP: &str = "  (no argument)  Start the client. Without a config, run the setup first.
  setup          Ask for the relay address and password, test them and save them.
  -h, --help     Show this help.
  -V, --version  Show the version.

The config is $XDG_CONFIG_HOME/tjattui/config.toml (default ~/.config/tjattui/config.toml).
TJATTUI_URL and TJATTUI_PASSWORD override the address and the password.
In the client, F1 shows the settings and the keys.
";

#[tokio::main]
async fn main() -> Result<()> {
    // reqwest is built with rustls-no-provider, so it needs a process default provider.
    // rustls 0.23.48 deprecates ring for its lack of post-quantum key exchange, see AGENTS.md.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["setup"] => {}
        ["-h" | "--help"] => {
            println!("tjattui: a terminal client for the WeeChat relay protocol.\n");
            print!("{USAGE}\n\n{HELP}");
            return Ok(());
        }
        ["-V" | "--version"] => {
            println!("tjattui {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {
            eprintln!("tjattui: unknown arguments: {}\n{USAGE}", args.join(" "));
            std::process::exit(2);
        }
    }
    let asked = args.first().map(String::as_str) == Some("setup");
    if asked || (config::needs_setup() && std::io::IsTerminal::is_terminal(&std::io::stdin())) {
        setup::run(&config::path()).await?;
        if asked {
            println!("If tjattui runs now, start it again to use them.");
            return Ok(());
        }
    }
    let cfg = config::load()?;
    theme::init(cfg.theme, cfg.ui.theme.as_deref());
    let (tx, mut rx) = unbounded_channel();
    let cmd = relay::spawn(cfg.url, cfg.password, cfg.pin, tx);
    let http = preview::client()?;
    preview::prune();
    let (img_tx, mut img_rx) = unbounded_channel();
    let (vid_tx, mut vid_rx) = unbounded_channel();

    let mut terminal = ratatui::init();
    // ratatui-image docs: query after the alternate screen and before the event stream starts.
    // kitty reads the images from shared memory when it answers the probe, ratatui-image 12.0.0.
    let picker = Picker::from_query_stdio_with_options(QueryStdioOptions {
        kitty_shared_memory_object: QueryStdioOptions::probe_kitty_smo(),
        ..Default::default()
    })
    .unwrap_or_else(|_| Picker::halfblocks());
    // Without the kitty keyboard protocol foot sends Alt-G as two writes, and between them the
    // Escape looks like a key of its own, https://sw.kovidgoyal.net/kitty/keyboard-protocol/
    execute!(
        std::io::stdout(),
        EnableMouseCapture,
        EnableBracketedPaste,
        EnableFocusChange,
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    )?;
    // The hook of ratatui::init restores the screen, but not the mouse mode and the pointer.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        leave();
        hook(info);
    }));
    let mut app = App::new(cmd, cfg.ui, cfg.path, picker, http, img_tx, vid_tx);
    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let result: Result<()> = async {
        loop {
            // The terminal shows the frame at once, so a large image does not flicker.
            execute!(std::io::stdout(), BeginSynchronizedUpdate)?;
            let frame = terminal.draw(|f| ui::draw(f, &mut app))?;
            app.screen = frame.buffer.clone();
            execute!(std::io::stdout(), EndSynchronizedUpdate)?;
            app.request_previews();
            tokio::select! {
                Some(Ok(ev)) = events.next() => {
                    match ev {
                        TermEvent::Key(k) => app.on_key(k),
                        TermEvent::Mouse(m) => app.on_mouse(m),
                        TermEvent::Paste(s) => app.on_paste(&s),
                        TermEvent::FocusGained => app.focused = true,
                        TermEvent::FocusLost => app.focused = false,
                        _ => {}
                    }
                }
                Some(ev) = rx.recv() => {
                    app.on_relay(ev);
                    while let Ok(ev) = rx.try_recv() {
                        app.on_relay(ev);
                    }
                }
                Some((url, res)) = img_rx.recv() => app.on_preview(url, res),
                // Only the newest frame is drawn when the draws fall behind.
                Some((id, ev)) = vid_rx.recv() => {
                    let mut last = Some((id, ev));
                    while let Ok((id, ev)) = vid_rx.try_recv() {
                        match ev {
                            video::VideoEvent::Frame(_) => last = Some((id, ev)),
                            end => {
                                if let Some((i, e)) = last.take() {
                                    app.on_video(i, e);
                                }
                                app.on_video(id, end);
                            }
                        }
                    }
                    if let Some((id, ev)) = last {
                        app.on_video(id, ev);
                    }
                }
                _ = tick.tick() => app.on_tick(),
                // About 30 frames a second while an animation runs.
                _ = tokio::time::sleep(Duration::from_millis(33)), if app.fx.is_running() || app.pulsing() => {}
                // A mention on screen breathes slowly: 10 frames a second are enough.
                _ = tokio::time::sleep(Duration::from_millis(100)),
                    if app.breathing() && !app.fx.is_running() && !app.pulsing() => {}
            }
            if app.quit {
                app.save_marks();
                return Ok(());
            }
        }
    }
    .await;
    leave();
    ratatui::restore();
    result
}

// Turns off what ratatui::restore does not know.
fn leave() {
    term::set_pointer(false);
    let _ = execute!(
        std::io::stdout(),
        EndSynchronizedUpdate,
        DisableMouseCapture,
        DisableBracketedPaste,
        DisableFocusChange,
        PopKeyboardEnhancementFlags
    );
}
