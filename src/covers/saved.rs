// SPDX-License-Identifier: GPL-2.0-or-later
//! Local, rebuildable cover data. One atomic file contains the verified EPUB's
//! policy inputs and the PNG made from that same EPUB, never a cached policy verdict.
use crate::{epub, shelf};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Serialize, Deserialize)]
struct Header {
    edition: String,
    source: shelf::FileStamp,
    identifiers: Vec<String>,
    png_hash: String,
}

pub(crate) struct Preview {
    pub(super) metadata: crate::metadata::Metadata,
    pub(super) png: Vec<u8>,
}

fn cache_path(root: &Path, id: &str) -> PathBuf {
    // Callers validate the edition ID through shelf::path or shelf::install.
    root.join(".stanza").join("covers-v1").join(id)
}

fn read(path: &Path, id: &str, source: &shelf::FileStamp) -> Option<Preview> {
    let bytes = fs::read(path).ok()?;
    let split = bytes.iter().position(|&b| b == b'\n')?;
    let header: Header = serde_json::from_slice(&bytes[..split]).ok()?;
    let png = &bytes[split + 1..];
    if header.edition != id || header.source != *source || header.png_hash != crate::sha256_hex(png)
    {
        return None;
    }
    Some(Preview {
        metadata: crate::metadata::Metadata {
            identifiers: header.identifiers,
            ..Default::default()
        },
        png: png.to_vec(),
    })
}

fn write(root: &Path, header: &Header, png: &[u8]) -> io::Result<()> {
    let dest = cache_path(root, &header.edition);
    let dir = dest.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let mut temp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut temp, header)?;
    temp.write_all(b"\n")?;
    temp.write_all(png)?;
    temp.persist(dest).map_err(|e| e.error)?;
    Ok(())
}

/// Called off the UI thread. An unavailable cache must never prevent opening or
/// importing a valid book. An unsupported cover still has verified policy inputs.
pub(crate) fn prepare(root: &Path, book: &epub::Book, source: shelf::FileStamp) -> Option<Preview> {
    let cover = book.cover.as_ref()?;
    let bytes = book.resource(cover).ok()?;
    let png = if book
        .resources
        .get(cover)
        .is_some_and(|mime| mime == "image/svg+xml")
    {
        super::svg::thumbnail(&bytes, book, cover)
    } else {
        super::thumbnail(bytes.to_vec()).ok()
    }
    .unwrap_or_default();
    // The book might have been replaced or removed while the worker rendered it.
    let installed = shelf::path(root, &book.id).ok()?;
    if shelf::FileStamp::read(&fs::symlink_metadata(installed).ok()?).ok()? != source {
        return None;
    }
    let header = Header {
        edition: book.id.clone(),
        source,
        identifiers: book.embedded_identifiers.clone(),
        png_hash: crate::sha256_hex(&png),
    };
    let _ = write(root, &header, &png);
    Some(Preview {
        metadata: crate::metadata::Metadata {
            identifiers: header.identifiers,
            ..Default::default()
        },
        png,
    })
}

pub(super) fn load(root: &Path, id: &str) -> Option<Preview> {
    let path = shelf::path(root, id).ok()?;
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let stamp = shelf::FileStamp::read(&meta).ok()?;
    if let Some(preview) = read(&cache_path(root, id), id, &stamp) {
        return Some(preview);
    }
    // Old installations have only the original art. Derive pixels and policy
    // inputs from the verified book, including when a stale cache was present.
    let verified = shelf::VerifiedFile::open(&path, id).ok()??;
    let book = epub::parse_verified_file(verified.file, id.to_owned()).ok()?;
    prepare(root, &book, verified.stamp)
}

pub(crate) fn remove(root: &Path, id: &str) -> io::Result<()> {
    match fs::remove_file(cache_path(root, id)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn importing_and_reloading_the_preview_do_not_hash_the_installed_epub() {
        let dir = tempfile::tempdir().unwrap();
        let mut image = io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(18, 24)
            .write_to(&mut image, image::ImageFormat::Png)
            .unwrap();
        let uid = "urn:synthetic:embedded-identifier";
        let bytes = crate::content_restrictions::cover_fixture_with_image(uid, image.get_ref());
        let mut book = epub::parse(&bytes).unwrap();
        // Catalog or cloud metadata is allowed to change independently of the EPUB.
        book.metadata.identifiers = vec!["urn:synthetic:supplement".into()];
        let mut temp = NamedTempFile::new_in(dir.path()).unwrap();
        temp.write_all(&bytes).unwrap();
        let (_, installed) =
            shelf::install_verified(dir.path(), &book.id, "Synthetic.epub", temp).unwrap();
        let before = shelf::DIGEST_READS.with(std::cell::Cell::get);
        let original = prepare(dir.path(), &book, installed.stamp).unwrap();
        assert!(original.png.starts_with(b"\x89PNG"));
        for _ in 0..2 {
            let cached = load(dir.path(), &book.id).unwrap();
            assert_eq!(cached.png, original.png);
            assert_eq!(cached.metadata.identifiers, [uid]);
        }
        assert_eq!(shelf::DIGEST_READS.with(std::cell::Cell::get), before);
        fs::remove_file(cache_path(dir.path(), &book.id)).unwrap();
        assert_eq!(load(dir.path(), &book.id).unwrap().png, original.png);
        assert_eq!(load(dir.path(), &book.id).unwrap().png, original.png);
        assert_eq!(shelf::DIGEST_READS.with(std::cell::Cell::get), before + 1);
    }
}
