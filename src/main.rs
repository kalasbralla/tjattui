mod app;
mod config;
mod model;
mod proto;
mod relay;
mod theme;
mod ui;

use std::time::Duration;

use anyhow::Result;
use futures_util::StreamExt;
use ratatui::crossterm::event::{Event as TermEvent, EventStream};
use tokio::sync::mpsc::unbounded_channel;

use crate::app::App;

#[tokio::main]
async fn main() -> Result<()> {
    let cfg = config::load()?;
    theme::set(cfg.theme);
    let (tx, mut rx) = unbounded_channel();
    let cmd = relay::spawn(cfg.url, cfg.password, tx);
    let mut app = App::new(cmd, cfg.ui, cfg.path);

    let mut terminal = ratatui::init();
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
