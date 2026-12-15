// SPDX-License-Identifier: GPL-2.0-or-later
//! Rasterize an EPUB cover at thumbnail resolution. SVG image references can only
//! read bounded raster images embedded in the SVG or packaged in this EPUB.
use crate::epub;
use resvg::{tiny_skia, usvg};
use std::{
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

pub(super) fn thumbnail(bytes: &[u8], book: &epub::Book, cover: &str) -> Option<Vec<u8>> {
    let budget = AtomicU64::new(16 * 1024 * 1024);
    let raster = |data: Arc<Vec<u8>>| {
        let reader = image::ImageReader::new(Cursor::new(data.as_slice()))
            .with_guessed_format()
            .ok()?;
        let format = reader.format()?;
        let (w, h) = reader.into_dimensions().ok()?;
        if w > 8192 || h > 8192 {
            return None;
        }
        budget
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                n.checked_sub(u64::from(w) * u64::from(h))
            })
            .ok()?;
        match format {
            image::ImageFormat::Jpeg => Some(usvg::ImageKind::JPEG(data)),
            image::ImageFormat::Png => Some(usvg::ImageKind::PNG(data)),
            image::ImageFormat::WebP => Some(usvg::ImageKind::WEBP(data)),
            _ => None,
        }
    };
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, data, _| raster(data)),
            resolve_string: Box::new(|href, _| {
                let path = epub::resolve(cover, href)?;
                if !book.resources.get(&path)?.starts_with("image/") {
                    return None;
                }
                raster(Arc::new(book.resource(&path).ok()?.to_vec()))
            }),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_data(bytes, &options).ok()?;
    let size = tree.size();
    let scale = (320.0 / size.width()).min(440.0 / size.height());
    let mut image = tiny_skia::Pixmap::new(
        (size.width() * scale).round().clamp(1., 320.) as u32,
        (size.height() * scale).round().clamp(1., 440.) as u32,
    )?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut image.as_mut(),
    );
    image.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renders_svg_paths_and_epub_relative_raster_art_at_thumbnail_size() {
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let bytes = crate::content_restrictions::cover_fixture_with_image(
            "urn:synthetic:svg",
            png.get_ref(),
        );
        let book = epub::parse(&bytes).unwrap();
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1200" height="1200"><rect width="1200" height="1200" fill="blue"/><image width="600" height="600" xlink:href="cover.jpg"/></svg>"#;
        let png = thumbnail(svg, &book, "images/cover.svg").unwrap();
        let img = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (320, 320));
        assert_eq!(img.get_pixel(10, 10).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(280, 280).0, [0, 0, 255, 255]);
    }
}
