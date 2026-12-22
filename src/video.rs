use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use anyhow::{Context, Result, bail};
use image::{DynamicImage, RgbImage};
use ratatui_image::protocol::StatefulProtocol;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

use crate::preview;

pub const FRAME_W: u32 = 640;
pub const FRAME_H: u32 = 360;
const FPS: u32 = 10;

pub enum VideoEvent {
    Frame(DynamicImage),
    End(Option<String>),
}

// The id tells the frames of an old player from the frames of the new one.
pub type VideoMsg = (u64, VideoEvent);

// A muted inline player: ffmpeg decodes the stream to raw frames at FPS, in real time (-re).
pub struct Player {
    pub url: String,
    pub id: u64,
    pub frame: Option<StatefulProtocol>,
    pub paused: bool,
    pid: Arc<AtomicU32>,
    task: JoinHandle<()>,
}

impl Drop for Player {
    // The task owns ffmpeg with kill_on_drop, so the abort stops it.
    fn drop(&mut self) {
        if self.paused {
            self.signal("-CONT");
        }
        self.task.abort();
    }
}

impl Player {
    pub fn start(url: String, id: u64, tx: UnboundedSender<VideoMsg>) -> Self {
        let pid = Arc::new(AtomicU32::new(0));
        let (u, p) = (url.clone(), pid.clone());
        let task = tokio::spawn(async move {
            let res = run(&u, id, &p, &tx).await;
            let _ = tx.send((id, VideoEvent::End(res.err().map(|e| format!("{e:#}")))));
        });
        Self {
            url,
            id,
            frame: None,
            paused: false,
            pid,
            task,
        }
    }

    // SIGSTOP holds ffmpeg where it is. The stream can time out after a long pause.
    pub fn toggle_pause(&mut self) {
        // ffmpeg does not run yet.
        if self.pid.load(Ordering::Relaxed) == 0 {
            return;
        }
        self.paused = !self.paused;
        self.signal(if self.paused { "-STOP" } else { "-CONT" });
    }

    fn signal(&self, sig: &str) {
        let pid = self.pid.load(Ordering::Relaxed);
        if pid != 0 {
            let _ = std::process::Command::new("kill")
                .args([sig, &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

// yt-dlp gives the stream of a video site. Other URLs are a video file.
async fn stream_url(url: &str) -> Result<String> {
    if !preview::is_video_site(url) {
        return Ok(url.to_string());
    }
    let out = Command::new("yt-dlp")
        .args([
            "-g",
            "--no-playlist",
            "--no-warnings",
            "-f",
            "best[height<=480][vcodec!=none]/best[vcodec!=none]/best",
            "--",
            url,
        ])
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await
        .context("run yt-dlp")?;
    if !out.status.success() {
        bail!(
            "yt-dlp failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(str::to_string)
        .context("yt-dlp gave no stream")
}

pub fn filter() -> String {
    format!(
        "fps={FPS},scale={FRAME_W}:{FRAME_H}:force_original_aspect_ratio=decrease,\
         pad={FRAME_W}:{FRAME_H}:(ow-iw)/2:(oh-ih)/2"
    )
}

async fn run(url: &str, id: u64, pid: &AtomicU32, tx: &UnboundedSender<VideoMsg>) -> Result<()> {
    let src = stream_url(url).await?;
    // A video file can come from anyone, so it gets the limits of its card.
    let limits: &[&str] = if preview::is_video_site(url) {
        &[]
    } else {
        &[
            "-protocol_whitelist",
            preview::MEDIA_PROTOCOLS,
            "-format_whitelist",
            preview::MEDIA_FORMATS,
        ]
    };
    let mut child = Command::new("ffmpeg")
        .env("http_proxy", preview::media_proxy().await?)
        .env_remove("no_proxy")
        .args(["-nostdin", "-loglevel", "error", "-re"])
        .args(limits)
        .args([
            "-i",
            &src,
            "-an",
            "-vf",
            &filter(),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("run ffmpeg")?;
    pid.store(child.id().unwrap_or(0), Ordering::Relaxed);
    let mut out = child.stdout.take().context("no ffmpeg stdout")?;
    // ffmpeg stops when nobody reads its errors, so they are read while it plays.
    let mut err = child.stderr.take().context("no ffmpeg stderr")?;
    let errors = tokio::spawn(async move {
        let mut text = Vec::new();
        let mut buf = [0; 4096];
        while let Ok(n @ 1..) = err.read(&mut buf).await {
            text.extend_from_slice(&buf[..n]);
            text.drain(..text.len().saturating_sub(4096));
        }
        String::from_utf8_lossy(&text).trim().to_string()
    });
    let mut buf = vec![0u8; (FRAME_W * FRAME_H * 3) as usize];
    loop {
        match out.read_exact(&mut buf).await {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => {
                pid.store(0, Ordering::Relaxed);
                return Err(e.into());
            }
        }
        let img = RgbImage::from_raw(FRAME_W, FRAME_H, buf.clone()).context("bad frame")?;
        if tx
            .send((id, VideoEvent::Frame(DynamicImage::ImageRgb8(img))))
            .is_err()
        {
            return Ok(());
        }
    }
    let status = child.wait().await;
    pid.store(0, Ordering::Relaxed);
    if !status?.success() {
        bail!("ffmpeg failed: {}", errors.await.unwrap_or_default());
    }
    Ok(())
}

// mpv plays with sound in its own window. It finds the stream of a site with yt-dlp itself.
// Without mpv the link goes to xdg-open.
pub fn open_mpv(url: &str) {
    if !crate::app::detach(std::process::Command::new("mpv").args([
        "--force-window=immediate",
        "--really-quiet",
        "--",
        url,
    ])) {
        crate::app::detach(std::process::Command::new("xdg-open").arg(url));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_filter() {
        assert_eq!(
            filter(),
            "fps=10,scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:(ow-iw)/2:(oh-ih)/2"
        );
    }
}
