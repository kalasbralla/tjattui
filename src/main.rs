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
use ratatui::crossterm::event::{Event as TermEvent, EventStream};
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
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;
    let (img_tx, mut img_rx) = unbounded_channel();

    let mut terminal = ratatui::init();
    // ratatui-image docs: query after the alternate screen and before the event stream starts.
    let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());
    let mut app = App::new(cmd, cfg.ui, cfg.path, picker, http, img_tx);
    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let result: Result<()> = async {
        loop {
            terminal.draw(|f| ui::draw(f, &mut app))?;
            tokio::select! {
                Some(Ok(ev)) = events.next() => {
                    if let TermEvent::Key(k) = ev {
                        app.on_key(k);
                    }
                }
                Some(ev) = rx.recv() => {
                    app.on_relay(ev);
                    while let Ok(ev) = rx.try_recv() {
                        app.on_relay(ev);
                    }
                }
                Some((url, res)) = img_rx.recv() => app.on_image(url, res),
                _ = tick.tick() => {}
            }
            if app.quit {
                return Ok(());
            }
        }
    }
    .await;
    ratatui::restore();
    result
}
