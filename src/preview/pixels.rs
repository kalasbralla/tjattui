// The pixels of the thumbnails, the tiles and the avatars.
use image::DynamicImage;
use ratatui::style::Color;
use ratatui_image::FontSize;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::StatefulProtocol;

use super::{IMAGE_COLS, IMAGE_ROWS, Pics, Thumb, VIDEO_COLS, VIDEO_ROWS};
use crate::config::ImageSize;

pub struct Mini {
    pub proto: StatefulProtocol,
    pub rows: usize,
    pub cols: u16,
    // The bg that a tile was made with, None for other copies.
    pub bg: Option<Color>,
}

// The box of the small copy of an image, and of the thumbnail of a card.
pub const CARD_BOX: (u16, usize) = (14, 3);

// The first width of a tile in the images grid. The panel sets the real one (App::tiles).
pub const TILE_COLS: u16 = 12;

// The space at the right and the bottom of a tile, in pixels in the color of bg.
const TILE_GAP: u32 = 3;

fn rgba(c: Color) -> image::Rgba<u8> {
    match c {
        Color::Rgb(r, g, b) => image::Rgba([r, g, b, 255]),
        _ => image::Rgba([0, 0, 0, 255]),
    }
}

// The pixels and the rows of a square that is cols cells wide.
fn square(picker: &Picker, cols: u16) -> (u32, u32, usize) {
    let f = picker.font_size();
    let (fw, fh) = (f.width.max(1) as u32, f.height.max(1) as u32);
    let w = cols as u32 * fw;
    let rows = (w as f64 / fh as f64).round().max(1.0) as u32;
    (w, rows * fh, rows as usize)
}

// A tile of cols cells: the middle of the image zoomed to a square that fills the cells, with
// a thin gap, so the tiles can touch.
pub fn tile(picker: &Picker, img: &DynamicImage, cols: u16, bg: Color) -> Mini {
    let (w, h, rows) = square(picker, cols);
    let side = w.min(h).saturating_sub(TILE_GAP).max(1);
    let pic = round(
        &img.resize_to_fill(side, side, image::imageops::FilterType::Triangle),
        bg,
    );
    let mut out = image::RgbaImage::from_pixel(w, h, rgba(bg));
    let x = w.saturating_sub(TILE_GAP + side) / 2;
    let y = h.saturating_sub(TILE_GAP + side) / 2;
    image::imageops::overlay(&mut out, &pic.to_rgba8(), x as i64, y as i64);
    Mini {
        proto: picker.new_resize_protocol(DynamicImage::ImageRgba8(out)),
        rows,
        cols,
        bg: Some(bg),
    }
}

// Rounded corners: the pixels outside a circle of radius r in each corner go to bg, with a soft
// edge of one pixel.
pub fn round(img: &DynamicImage, bg: Color) -> DynamicImage {
    let bg = rgba(bg);
    let mut out = img.to_rgba8();
    let (w, h) = out.dimensions();
    let r = (w.min(h) as f32 / 10.0).clamp(3.0, 14.0);
    for y in 0..h {
        for x in 0..w {
            let dx = if (x as f32) < r {
                r - x as f32 - 0.5
            } else if (x as f32) >= w as f32 - r {
                x as f32 + 0.5 - (w as f32 - r)
            } else {
                continue;
            };
            let dy = if (y as f32) < r {
                r - y as f32 - 0.5
            } else if (y as f32) >= h as f32 - r {
                y as f32 + 0.5 - (h as f32 - r)
            } else {
                continue;
            };
            // How much of the pixel is inside the corner circle.
            let k = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let p = out.get_pixel_mut(x, y);
            let mix = |i: usize| (p[i] as f32 * k + bg[i] as f32 * (1.0 - k)).round() as u8;
            *p = image::Rgba([mix(0), mix(1), mix(2), 255]);
        }
    }
    DynamicImage::ImageRgba8(out)
}

// A 5 x 5 identicon of the nick, mirrored as a GitHub avatar, in a square of cols cells.
pub fn identicon(picker: &Picker, nick: &str, fg: Color, bg: Color, cols: u16) -> Mini {
    let (w, h, rows) = square(picker, cols);
    let h32 = nick
        .to_lowercase()
        .bytes()
        .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    let side = w.min(h);
    let cell = side / 6;
    let (ox, oy) = ((w - cell * 5) / 2, (h - cell * 5) / 2);
    let mut img = image::RgbaImage::from_pixel(w, h, rgba(bg));
    for y in 0..5u32 {
        for x in 0..3u32 {
            if h32 >> (y * 3 + x) & 1 == 0 {
                continue;
            }
            for cx in [x, 4 - x] {
                for py in 0..cell {
                    for px in 0..cell {
                        img.put_pixel(ox + cx * cell + px, oy + y * cell + py, rgba(fg));
                    }
                }
            }
        }
    }
    Mini {
        proto: picker.new_resize_protocol(round(
            &DynamicImage::ImageRgba8(img),
            crate::theme::get().bg,
        )),
        rows,
        cols,
        bg: Some(bg),
    }
}

// The image fits into cols x rows cells. Mini keeps the cells that it fills, so the images can
// sit side by side with no space.
pub fn mini(picker: &Picker, img: &DynamicImage, (cols, rows): (u16, usize)) -> Mini {
    let f = picker.font_size();
    let (fw, fh) = (f.width.max(1) as f64, f.height.max(1) as f64);
    let (w, h) = (img.width().max(1) as f64, img.height().max(1) as f64);
    let s = (cols as f64 * fw / w).min(rows as f64 * fh / h).min(1.0);
    let c = ((w * s / fw).ceil() as u16).clamp(1, cols);
    let r = ((h * s / fh).ceil() as usize).clamp(1, rows);
    let side = (cols as f64 * fw).max(rows as f64 * fh).ceil() as u32;
    Mini {
        proto: picker.new_resize_protocol(round(
            &shrink(img.clone(), side.max(1)),
            crate::theme::get().card,
        )),
        rows: r,
        cols: c,
        bg: None,
    }
}

pub fn make_thumb(picker: &Picker, p: Pics, video: bool) -> Thumb {
    let (cols, max) = if video {
        (VIDEO_COLS, VIDEO_ROWS)
    } else {
        (IMAGE_COLS, IMAGE_ROWS)
    };
    let rows = fit_rows(
        p.thumb.width(),
        p.thumb.height(),
        picker.font_size(),
        cols,
        max,
    );
    let small = mini(picker, &p.full, CARD_BOX);
    Thumb {
        proto: picker.new_resize_protocol(round(&p.thumb, crate::theme::get().bg)),
        rows,
        cols,
        full: p.full,
        mini: Some(small),
    }
}

// The thumbnail of an image link, in the size of [ui] image_size.
pub fn image_thumb(picker: &Picker, full: DynamicImage, size: ImageSize) -> Thumb {
    let font = picker.font_size();
    let img = shrink(full.clone(), size.side());
    let rows = fit_rows(img.width(), img.height(), font, size.cols(), size.rows());
    let small = tile(picker, &full, TILE_COLS, crate::theme::get().bg);
    Thumb {
        proto: picker.new_resize_protocol(round(&img, crate::theme::get().bg)),
        rows,
        cols: size.cols(),
        full,
        mini: Some(small),
    }
}

// The rows that the image fills when Resize::Fit puts it into cols x max cells.
pub fn fit_rows(w: u32, h: u32, font: FontSize, cols: u16, max: usize) -> usize {
    let (cw, ch) = (font.width.max(1) as u32, font.height.max(1) as u32);
    let max_w = cols as u32 * cw;
    let h = if w > max_w { h * max_w / w } else { h };
    (h.div_ceil(ch) as usize).clamp(1, max)
}

pub(super) fn shrink(img: DynamicImage, max: u32) -> DynamicImage {
    if img.width() > max || img.height() > max {
        img.thumbnail(max, max)
    } else {
        img
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_corners() {
        let img = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            100,
            60,
            image::Rgba([255, 255, 255, 255]),
        ));
        let out = round(&img, Color::Rgb(0, 0, 0)).to_rgba8();
        assert_eq!(out.get_pixel(0, 0)[0], 0);
        assert_eq!(out.get_pixel(99, 59)[0], 0);
        assert_eq!(out.get_pixel(50, 0)[0], 255);
        assert_eq!(out.get_pixel(50, 30)[0], 255);
    }

    #[test]
    fn counts_image_rows() {
        let font = FontSize {
            width: 10,
            height: 20,
        };
        assert_eq!(fit_rows(160, 90, font, IMAGE_COLS, IMAGE_ROWS), 5);
        assert_eq!(fit_rows(160, 160, font, IMAGE_COLS, IMAGE_ROWS), IMAGE_ROWS);
        assert_eq!(fit_rows(400, 100, font, IMAGE_COLS, IMAGE_ROWS), 3);
        assert_eq!(fit_rows(1, 1, font, IMAGE_COLS, IMAGE_ROWS), 1);
    }
}
