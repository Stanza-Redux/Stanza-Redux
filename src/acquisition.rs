// SPDX-License-Identifier: GPL-2.0-or-later
//! Match catalog publications to library editions and manage a cancellable EPUB transfer.
use crate::*;

pub type BookIndex = std::collections::HashMap<String, String>;

#[derive(Clone)]
pub struct Download {
    url: String,
    pub received: u64,
    pub total: Option<u64>,
    importing: bool,
}
impl Download {
    fn message(&self) -> String {
        if self.importing {
            return res::str::importing_book().format();
        }
        let received = day::format_decimal(self.received as f64 / 1_048_576., 1);
        match self.total {
            Some(n) => res::str::download_progress_total(res::str::DownloadProgressTotal {
                received,
                total: day::format_decimal(n as f64 / 1_048_576., 1),
            }),
            None if self.received == 0 => res::str::downloading(),
            None => res::str::download_progress(received),
        }
        .format()
    }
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
        catalog: &metadata::Metadata,
    ) -> Result<epub::Book, AppError> {
        let db = self
            .database
            .get_untracked()
            .ok_or_else(|| AppError::new(res::str::database_unavailable))?;
        let (bytes, parsed) = covers::background(move || {
            let parsed = epub::parse(&bytes);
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
            let result = match fetch_bytes(&link.url, 64 * 1024 * 1024, Some(self)).await {
                Ok((bytes, _)) => {
                    self.download.update(|active| {
                        if let Some(d) = active {
                            d.importing = true;
                        }
                    });
                    self.import_book(bytes, &metadata).await.map(|_| ())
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

fn transfer(a: App) -> impl Piece {
    let fraction = move || {
        a.download.with(|d| {
            let d = d.as_ref()?;
            if d.importing {
                return Some(1.);
            }
            Some(d.received as f64 / d.total.filter(|&n| n > 0)? as f64)
        })
    };
    column((
        when(
            move || fraction().is_some(),
            move || {
                progress(move || fraction().unwrap_or_default())
                    .a11y(|a| a.role(Role::Meter).label(res::str::downloading()))
                    .id(id!(download_bar))
                    .grow(Dimension::Width)
            },
        )
        .otherwise(spinner),
        label(move || {
            a.download
                .with(|d| d.as_ref().map(Download::message).unwrap_or_default())
        })
        .font(Font::Footnote)
        .secondary(),
        when(
            move || {
                a.download
                    .with(|d| d.as_ref().is_some_and(|d| !d.importing))
            },
            move || {
                button(res::str::cancel())
                    .action(move || a.cancel_download())
                    .id(id!(cancel_download))
            },
        ),
    ))
    .spacing(Space::S)
    .id(id!(download_progress))
}

pub fn controls(
    a: App,
    current: Signal<opds::Publication>,
    epub: Signal<Option<opds::Link>>,
    shown: Signal<Option<metadata::Metadata>>,
    owned: Memo<Option<String>>,
) -> impl Piece {
    when(
        move || {
            a.download.with(|d| {
                d.as_ref()
                    .is_some_and(|d| epub.with(|l| l.as_ref().is_some_and(|l| l.url == d.url)))
            })
        },
        move || transfer(a),
    )
    .otherwise(move || {
        when(
            move || owned.get().is_some(),
            move || {
                column((
                    label(res::str::in_library())
                        .font(Font::Footnote)
                        .secondary(),
                    button(res::str::read())
                        .prominent()
                        .enabled(move || !a.busy.get())
                        .action(move || {
                            if let Some(id) = owned.get() {
                                a.load(id);
                            }
                        })
                        .id(id!(read_catalog_book))
                        .height(50.)
                        .grow(Dimension::Width),
                ))
                .spacing(Space::XS)
            },
        )
        .otherwise(move || {
            button(move || match epub.get().and_then(|l| l.length) {
                Some(n) => res::str::download_size(megabytes(n)).format(),
                None => res::str::download().format(),
            })
            .prominent()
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
    })
}
