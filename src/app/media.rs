// Links, images and videos: their previews, the lightbox and the player.
use super::*;

impl App {
    pub fn request_previews(&mut self) {
        while self.fetches.try_join_next().is_some() {}
        if !self.ui.previews {
            if !self.fetches.is_empty() {
                self.fetches.abort_all();
                self.previews.drop_loading();
            }
            return;
        }
        let Some(b) = self.buffer() else {
            return;
        };
        // An open profile wants the 60 newest links of its nick too.
        let mut want = self.visible_urls.clone();
        if let Some(p) = &self.profile {
            let mine = b.lines.iter().rev().filter(|l| {
                l.nick
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&p.nick))
            });
            want.extend(
                mine.flat_map(|l| l.urls.iter().map(|r| l.message[r.clone()].to_string()))
                    .take(60),
            );
        }
        want.extend(self.link_info.clone());
        let urls = preview::wanted(b, &want);
        for url in self.previews.want(urls) {
            self.previews.insert(url.clone(), Preview::Loading);
            let (http, images) = (self.http.clone(), self.images.clone());
            let videos = self.ui.preview_videos;
            self.fetches.spawn(preview::load(http, url, videos, images));
        }
    }

    pub fn on_preview(&mut self, url: String, res: Result<Fetch>) {
        let p = match res {
            Ok(Fetch::Image(p)) => Preview::Image(Box::new(preview::image_thumb(
                &self.picker,
                p.full,
                self.ui.image_size,
            ))),
            Ok(Fetch::Card(card, pics)) => {
                // Only a video file has a big slot under its card, for the poster and the player.
                // Each other card shows the small copy of its image beside its text.
                let file = card.video && !preview::is_video_site(&url);
                let thumb = pics.map(|p| preview::make_thumb(&self.picker, p, file));
                let rows = match &thumb {
                    _ if !file => 0,
                    Some(t) => t.rows,
                    None => preview::fit_rows(
                        FRAME_W,
                        FRAME_H,
                        self.picker.font_size(),
                        VIDEO_COLS,
                        VIDEO_ROWS,
                    ),
                };
                Preview::Card(Box::new(CardView { card, thumb, rows }))
            }
            Ok(Fetch::Other) => Preview::Skip,
            Err(_) => Preview::Failed,
        };
        self.previews.insert(url, p);
    }

    pub fn font_size(&self) -> FontSize {
        self.picker.font_size()
    }

    pub(super) fn open_link(&self) {
        let url = self.buffer().and_then(|b| {
            b.lines
                .iter()
                .rev()
                .find_map(|l| l.urls.last().map(|r| l.message[r.clone()].to_string()))
        });
        if let Some(url) = url {
            xdg_open(&url);
        }
    }

    pub fn is_video(&self, url: &str) -> bool {
        matches!(self.previews.get(url), Some(Preview::Card(c)) if c.card.video)
    }

    // A video plays in its slot. The second time it fills the screen.
    pub(super) fn play(&mut self, url: &str) {
        if self.player.as_ref().is_some_and(|p| p.url == url) {
            self.video_full = true;
            return;
        }
        self.next_video += 1;
        self.video_full = false;
        self.player = Some(Player::start(
            url.to_string(),
            self.next_video,
            self.videos.clone(),
        ));
        self.toast("loading the video");
    }

    pub fn stop_video(&mut self) {
        self.player = None;
        self.video_full = false;
    }

    pub fn on_video(&mut self, id: u64, ev: VideoEvent) {
        let Some(p) = self.player.as_mut().filter(|p| p.id == id) else {
            return;
        };
        match ev {
            VideoEvent::Frame(img) => {
                if p.frame.is_none() {
                    self.toast = None;
                }
                p.frame = Some(self.picker.new_resize_protocol(img));
            }
            VideoEvent::End(err) => {
                self.stop_video();
                if let Some(e) = err {
                    self.toast(format!("video: {e}"));
                }
            }
        }
    }

    // An image with a preview opens in the big view, a video plays, each other link opens in
    // the browser.
    pub(super) fn open_url(&mut self, url: &str, browser: bool) {
        if !browser && self.is_video(url) {
            // A video site opens in mpv, which gets the stream with yt-dlp. A video file plays
            // in its slot.
            if preview::is_video_site(url) {
                video::open_mpv(url);
                self.toast("opening the video in mpv");
            } else {
                self.play(url);
            }
            return;
        }
        if !browser && matches!(self.previews.get(url), Some(Preview::Image(_))) {
            let items = self.image_urls();
            let index = items.iter().position(|u| u == url).unwrap_or(0);
            self.show_image(items, index);
            if self.viewer.is_none() {
                xdg_open(url);
            }
            return;
        }
        xdg_open(url);
    }

    // The URLs of the buffer that have an image preview, oldest first.
    pub fn image_urls(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(b) = self.buffer() {
            for l in &b.lines {
                for r in &l.urls {
                    let u = &l.message[r.clone()];
                    if matches!(self.previews.get(u), Some(Preview::Image(_)))
                        && !out.iter().any(|o| o == u)
                    {
                        out.push(u.to_string());
                    }
                }
            }
        }
        out
    }

    fn show_image(&mut self, items: Vec<String>, index: usize) {
        let Some(url) = items.get(index).cloned() else {
            return;
        };
        let Some(Preview::Image(th)) = self.previews.get(&url) else {
            return;
        };
        let full = th.full.clone();
        self.viewer = Some(Viewer {
            url,
            size: (full.width(), full.height()),
            proto: self.picker.new_resize_protocol(full),
            items,
            index,
        });
    }

    pub(super) fn step_image(&mut self, delta: isize) {
        let Some(v) = self.viewer.take() else { return };
        let n = v.items.len().max(1) as isize;
        let i = (v.index as isize + delta).rem_euclid(n) as usize;
        let items = v.items.clone();
        self.viewer = Some(v);
        self.show_image(items, i);
    }

    // Make the tiles of these images cols wide in the bg of the theme, when they are not.
    pub fn tiles(&mut self, urls: &[String], cols: u16) {
        let bg = theme::get().bg;
        for url in urls {
            if let Some(Preview::Image(th)) = self.previews.get_mut(url)
                && th
                    .mini
                    .as_ref()
                    .is_none_or(|m| m.cols != cols || m.bg != Some(bg))
            {
                th.mini = Some(preview::tile(&self.picker, &th.full, cols, bg));
            }
        }
    }

    pub fn avatar(&mut self, nick: &str, cols: u16) -> &mut preview::Mini {
        let th = theme::get();
        let key = format!("{}:{}:{cols}", nick.to_lowercase(), th.name);
        let (fg, bg) = (th.nick(nick), theme::mix(th.nick(nick), th.bg, 0.14));
        let picker = &self.picker;
        self.avatars
            .entry(key)
            .or_insert_with(|| preview::identicon(picker, nick, fg, bg, cols))
    }
}
