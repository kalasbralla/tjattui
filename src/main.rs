mod app;
mod config;
mod model;
mod preview;
mod proto;
mod relay;
mod theme;
mod ui;

use std::time::Duration;

use anyhow::Result;
use futures_util::StreamExt;
use ratatui::crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, Event as TermEvent, EventStream,
};
use ratatui::crossterm::execute;
use ratatui_image::picker::Picker;
use tokio::sync::mpsc::unbounded_channel;

use crate::app::App;

#[tokio::main]
async fn main() -> Result<()> {
    // reqwest is built with rustls-no-provider, so it needs a process default provider.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cfg = config::load()?;
    theme::set(cfg.theme);
    let (tx, mut rx) = unbounded_channel();
    let cmd = relay::spawn(cfg.url, cfg.password, tx);
    // Wikimedia sites answer 403 without a User-Agent, https://meta.wikimedia.org/wiki/User-Agent_policy
    let http = reqwest::Client::builder()
        .user_agent(concat!("tjattui/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(10))
        .build()?;
    let (img_tx, mut img_rx) = unbounded_channel();

    let mut terminal = ratatui::init();
    // ratatui-image docs: query after the alternate screen and before the event stream starts.
    let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
    execute!(std::io::stdout(), EnableMouseCapture)?;
    let mut app = App::new(cmd, cfg.ui, cfg.path, picker, http, img_tx);
    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let result: Result<()> = async {
        loop {
            terminal.draw(|f| ui::draw(f, &mut app))?;
            app.request_previews();
            tokio::select! {
                Some(Ok(ev)) = events.next() => {
                    match ev {
                        TermEvent::Key(k) => app.on_key(k),
                        TermEvent::Mouse(m) => app.on_mouse(m),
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
                _ = tick.tick() => {}
            }
            if app.quit {
                return Ok(());
            }
        }
    }
    .await;
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}
