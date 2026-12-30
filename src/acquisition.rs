// SPDX-License-Identifier: GPL-2.0-or-later
//! Match catalog publications to library editions and manage a cancellable EPUB transfer.
use crate::*;
use sha2::{Digest, Sha256};

pub type BookIndex = std::collections::HashMap<String, String>;

#[derive(Clone)]
pub struct Download {
    url: String,
    pub received: u64,
    pub total: Option<u64>,
    importing: bool,
}
impl Download {
    fn fraction(&self) -> Option<f64> {
        if self.importing {
            return Some(1.);
        }
        Some((self.received as f64 / self.total.filter(|n| *n > 0)? as f64).clamp(0., 1.))
    }
    fn button_title(&self) -> String {
        if self.importing {
            return res::str::importing_book().format();
        }
        let progress = match self.fraction() {
            Some(fraction) => day::format_percent(fraction, 0),
            None if self.received == 0 => res::str::downloading().format(),
            None => megabytes(self.received),
        };
        res::str::cancel_download_progress(progress).format()
    }
}

/// Some OPDS acquisition URLs return a browser download page before the EPUB.
/// Follow only its immediate, declarative navigation. Keep the stable catalog URL
/// as the edition identity; the destination can contain a short-lived token.
async fn fetch_epub(
    url: &str,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<(Vec<u8>, String), AppError> {
    let client = http_client();
    let mut url = url.to_owned();
    let mut visited = Vec::new();
    loop {
        let response = http_get(
            &client,
            &url,
            "application/epub+zip, application/octet-stream;q=0.9, */*;q=0.1",
        )
        .await?;
        let mime = response
            .header("Content-Type")
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim();
        let mut html = mime.eq_ignore_ascii_case("text/html")
            || mime.eq_ignore_ascii_case("application/xhtml+xml");
        let base = response.url().to_owned();
        let limit = if html { PAGE_LIMIT } else { 64 * 1024 * 1024 };
        let mut hash = Sha256::new();
        let mut hashed = 0;
        let bytes = read_body(response, limit, |bytes, total| {
            if !html && hashed == 0 {
                // The Harmony HTTP bridge can finish a short response before its headers arrive.
                let Some(markup) = markup_prefix(bytes) else {
                    return Ok(());
                };
                html = markup;
            }
            if html {
                if bytes.len() > PAGE_LIMIT || total.is_some_and(|n| n > PAGE_LIMIT as u64) {
                    return Err(AppError::new(res::str::download_limit));
                }
            } else {
                hash.update(&bytes[hashed..]);
                hashed = bytes.len();
                progress(hashed as u64, total);
            }
            Ok(())
        })
        .await?;
        if !html {
            hash.update(&bytes[hashed..]);
            return Ok((bytes, hex::encode(hash.finalize())));
        }
        if visited.len() == 3 || visited.contains(&base) {
            return Err(AppError::new(res::str::download_web_page));
        }
        url = download_destination(&bytes, &base)
            .ok_or_else(|| AppError::new(res::str::download_web_page))?;
        visited.push(base);
    }
}

const PAGE_LIMIT: usize = 512 * 1024;

/// Wait for a possible UTF-8 BOM and leading whitespace without scanning the whole download.
fn markup_prefix(bytes: &[u8]) -> Option<bool> {
    const BOM: &[u8] = b"\xef\xbb\xbf";
    const PROBE: usize = 512;
    let prefix = &bytes[..bytes.len().min(PROBE)];
    if prefix.len() < BOM.len() && BOM.starts_with(prefix) {
        return None;
    }
    let text = prefix
        .strip_prefix(BOM)
        .unwrap_or(prefix)
        .trim_ascii_start();
    text.first()
        .map(|first| *first == b'<')
        .or_else(|| (prefix.len() == PROBE).then_some(false))
}

fn download_destination(page: &[u8], document_url: &str) -> Option<String> {
    use html5gum::{DefaultEmitter, Token, Tokenizer};
    let mut emitter = DefaultEmitter::<()>::default();
    emitter.naively_switch_states(true);
    let mut base = None;
    for token in Tokenizer::new_with_emitter(page, emitter).flatten() {
        let tag = match token {
            Token::EndTag(tag) if tag.name.as_slice() == b"head" => break,
            Token::StartTag(tag) if tag.name.as_slice() == b"body" => break,
            Token::StartTag(tag) => tag,
            _ => continue,
        };
        let attr = |name: &[u8]| std::str::from_utf8(&tag.attributes.get(name)?.value).ok();
        match tag.name.as_slice() {
            b"base" if base.is_none() => {
                base = attr(b"href").and_then(|s| opds::resolve(document_url, s).ok())
            }
            b"meta"
                if attr(b"http-equiv")
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("refresh")) =>
            {
                let Some((delay, target)) = attr(b"content").and_then(|v| v.split_once(';')) else {
                    continue;
                };
                let Some((key, href)) = target.split_once('=') else {
                    continue;
                };
                let href = href.trim().trim_matches(['\'', '"']);
                if delay.trim() == "0" && key.trim().eq_ignore_ascii_case("url") && !href.is_empty()
                {
                    return opds::resolve(base.as_deref().unwrap_or(document_url), href).ok();
                }
            }
            _ => {}
        }
    }
    None
}

impl App {
    pub fn local_edition(
        self,
        p: &opds::Publication,
        resolved: Option<&opds::Link>,
    ) -> Option<String> {
        self.catalog_books?.with(|books| {
            resolved
                .and_then(|l| books.get(&l.url))
                .or_else(|| p.catalog_keys().find_map(|key| books.get(key)))
                .cloned()
        })
    }

    /// File opens and catalog acquisitions share parsing and persistence. The caller decides
    /// whether the imported book should be presented.
    pub async fn import_book(
        self,
        bytes: Vec<u8>,
        received_id: Option<String>,
        catalog: &metadata::Metadata,
    ) -> Result<epub::Book, AppError> {
        let db = self
            .database
            .get_untracked()
            .ok_or_else(|| AppError::new(res::str::database_unavailable))?;
        let (bytes, parsed) = covers::background(move || {
            let id = received_id.unwrap_or_else(|| sha256_hex(&bytes));
            let parsed = epub::parse_hashed(&bytes, id);
            (bytes, parsed)
        })
        .await?;
        let mut book = parsed?;
        if db.try_book(&book.id).map_err(|e| e.to_string())?.is_some() {
            if let Some(saved) = db.metadata(&book.id) {
                book.metadata = saved;
            }
            if !catalog.acquisition.is_empty() {
                book.metadata.supplement(catalog);
                db.save_metadata(&book.id, &book.metadata)
                    .map_err(|e| e.to_string())?;
            }
        } else {
            book.metadata.supplement(catalog);
            storage::store_book(&db, &book, bytes).await?;
        }
        Ok(book)
    }

    fn acquire(self, link: opds::Link, mut metadata: metadata::Metadata) {
        if self.download.get_untracked().is_some() {
            return;
        }
        metadata.acquisition.clone_from(&link.url);
        metadata.bytes = metadata.bytes.or(link.length);
        if !metadata.catalog_keys.contains(&link.url) {
            metadata.catalog_keys.push(link.url.clone());
        }
        self.download.set(Some(Download {
            url: link.url.clone(),
            received: 0,
            total: link.length,
            importing: false,
        }));
        let task = day::task(async move {
            let fetched = fetch_epub(&link.url, |received, total| {
                self.download.update(|active| {
                    if let Some(download) = active {
                        download.received = received;
                        download.total = total.or(download.total);
                    }
                })
            })
            .await;
            let result = match fetched {
                Ok((bytes, id)) => {
                    self.download.update(|active| {
                        if let Some(d) = active {
                            d.importing = true;
                        }
                    });
                    self.import_book(bytes, Some(id), &metadata)
                        .await
                        .map(|_| ())
                }
                Err(e) => Err(e),
            };
            self.download.set(None);
            self.download_task.set(None);
            if let Err(e) = result {
                self.error(e);
            }
        });
        if !task.is_finished() {
            self.download_task.set(Some(task));
        }
    }
    fn cancel_download(self) {
        if self
            .download
            .with_untracked(|d| d.as_ref().is_some_and(|d| !d.importing))
        {
            if let Some(task) = self.download_task.get_untracked() {
                task.abort();
            }
            self.download_task.set(None);
            self.download.set(None);
        }
    }
}

pub fn controls(
    a: App,
    current: Signal<opds::Publication>,
    epub: Signal<Option<opds::Link>>,
    shown: Signal<Option<metadata::Metadata>>,
    owned: Memo<Option<String>>,
) -> impl Piece {
    let transfer = move || {
        a.download.with(|d| {
            d.as_ref()
                .filter(|d| epub.with(|l| l.as_ref().is_some_and(|l| l.url == d.url)))
                .cloned()
        })
    };
    let action = when(
        move || transfer().is_some(),
        move || {
            button(move || transfer().map(|d| d.button_title()).unwrap_or_default())
                .plain()
                .enabled(move || transfer().is_some_and(|d| !d.importing))
                .action(move || a.cancel_download())
                .id(id!(cancel_download))
                .height(50.)
                .grow(Dimension::Width)
        },
    )
    .otherwise(move || {
        when(
            move || owned.get().is_some(),
            move || {
                button(res::str::open_book())
                    .plain()
                    .enabled(move || !a.busy.get())
                    .action(move || {
                        if let Some(id) = owned.get() {
                            a.load(id, true);
                        }
                    })
                    .id(id!(read_catalog_book))
                    .height(50.)
                    .grow(Dimension::Width)
            },
        )
        .otherwise(move || {
            button(move || match epub.get().and_then(|l| l.length) {
                Some(n) => res::str::download_size(megabytes(n)).format(),
                None => res::str::download().format(),
            })
            .plain()
            .enabled(move || epub.get().is_some() && !a.busy.get() && a.download.get().is_none())
            .action(move || {
                let p = current.get_untracked();
                if let Some(link) = epub.get_untracked()
                    && !content_restrictions::publication_hidden(&p)
                {
                    let mut metadata = shown
                        .get_untracked()
                        .unwrap_or_else(|| p.summary_metadata());
                    metadata.catalog_keys = p.catalog_keys().map(str::to_owned).collect();
                    a.acquire(link, metadata);
                }
            })
            .id(id!(download_book))
            .height(50.)
            .grow(Dimension::Width)
        })
    });
    let track = canvas(move |draw, size| {
        let rect = Rect::new(0., 0., size.width, size.height);
        let shape = Shape::RoundedRect(rect, 10.);
        draw.fill(shape.clone(), SystemColor::Accent.with_alpha(0.14));
        if let Some(fraction) = transfer().and_then(|d| d.fraction()) {
            let width = size.width * fraction;
            let left = if is_rtl() { size.width - width } else { 0. };
            draw.clipped(shape, |draw| {
                draw.fill(
                    Shape::Rect(Rect::new(left, 0., width, size.height)),
                    SystemColor::Accent.with_alpha(0.36),
                );
            });
        }
    })
    .a11y(|a| a.decorative())
    .id_of(move || {
        if transfer().and_then(|d| d.fraction()).is_some() {
            id!(download_bar)
        } else {
            id!(download_track)
        }
    })
    .height(50.)
    .grow(Dimension::Width)
    .overlay_aligned(
        Alignment::Leading,
        when(
            move || transfer().is_some_and(|d| d.fraction().is_none()),
            || {
                spinner()
                    .frame(18., 18.)
                    .padding(Space::S)
                    .a11y(|a| a.decorative())
            },
        ),
    );
    zstack((track, action))
        .height(50.)
        .grow(Dimension::Width)
        .id(id!(catalog_book_action))
}

#[cfg(test)]
mod tests {
    use super::download_destination;

    #[test]
    fn resolves_the_download_pages_immediate_refresh() {
        let page = br#"<!doctype html><html><head><base href="/files/">
            <meta HTTP-EQUIV="Refresh" content="0; URL='book.epub?token=test&amp;edition=1'">
            </head></html>"#;
        assert_eq!(
            download_destination(page, "https://example.org/catalog/book.epub").as_deref(),
            Some("https://example.org/files/book.epub?token=test&edition=1")
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn ingestion_hashes_only_the_final_epub_in_wire_order() {
        use std::io::{BufRead, Write};
        let expected = crate::content_restrictions::cover_fixture("urn:synthetic:transfer");
        let fixture = expected.clone();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let serve = std::thread::spawn(move || {
            for (path, target, header) in [
                (
                    "/start",
                    Some("untyped"),
                    "Content-Type: application/xhtml+xml\r\n",
                ),
                ("/untyped", Some("mislabeled"), ""),
                (
                    "/mislabeled",
                    Some("book"),
                    "Content-Type: application/epub+zip\r\n",
                ),
                ("/book", None, "Content-Type: application/epub+zip\r\n"),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = std::io::BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                request.read_line(&mut line).unwrap();
                assert_eq!(line, format!("GET {path} HTTP/1.1\r\n"));
                loop {
                    line.clear();
                    assert!(request.read_line(&mut line).unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                }
                write!(stream, "HTTP/1.1 200 OK\r\n{header}").unwrap();
                if let Some(target) = target {
                    let page = format!(
                        "<html><head><meta http-equiv='refresh' content='0;url={target}'></head></html>"
                    );
                    write!(
                        stream,
                        "Content-Length: {}\r\nConnection: close\r\n\r\n",
                        page.len()
                    )
                    .unwrap();
                    stream.write_all(page.as_bytes()).unwrap();
                } else {
                    stream
                        .write_all(b"Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n")
                        .unwrap();
                    for chunk in fixture.chunks(97) {
                        write!(stream, "{:x}\r\n", chunk.len()).unwrap();
                        stream.write_all(chunk).unwrap();
                        stream.write_all(b"\r\n").unwrap();
                    }
                    stream.write_all(b"0\r\n\r\n").unwrap();
                }
            }
        });
        let mut received = 0;
        let (bytes, id) = futures_lite::future::block_on(super::fetch_epub(
            &format!("http://{address}/start"),
            |count, total| {
                // Only the EPUB is chunked. The landing pages must never count toward progress.
                assert_eq!(total, None);
                assert!(count >= received);
                received = count;
            },
        ))
        .unwrap();
        assert_eq!(bytes, expected);
        serve.join().unwrap();
        assert_eq!(received, bytes.len() as u64);
        assert_eq!(crate::epub::parse(&expected).unwrap().id, id);
    }

    #[test]
    fn classifies_split_markup_prefixes_before_reporting_book_bytes() {
        for prefix in [b"".as_slice(), b"\xef", b"\xef\xbb", b"\xef\xbb\xbf \r\n"] {
            assert_eq!(super::markup_prefix(prefix), None);
        }
        assert_eq!(super::markup_prefix(b"\xef\xbb\xbf \r\n<"), Some(true));
        assert_eq!(super::markup_prefix(b"P"), Some(false));
        assert_eq!(super::markup_prefix(&[b' '; 512]), Some(false));
    }

    #[test]
    fn ignores_pages_without_an_immediate_http_download() {
        for page in [
            "<head><meta http-equiv='refresh' content='5; url=shop'></head>",
            "<head><meta http-equiv='refresh' content='0; url=file:///book.epub'></head>",
            "<head><script>let tag = \"<meta http-equiv=refresh content='0; url=wrong'>\"</script></head>",
            "<body><a href='sample.epub'>Sample</a></body>",
        ] {
            assert_eq!(
                download_destination(page.as_bytes(), "https://example.org/"),
                None
            );
        }
    }
}
