// SPDX-License-Identifier: GPL-2.0-or-later
//! One import path for the picker and operating-system document activation.
use crate::*;

fn separate_reader() -> bool {
    !cfg!(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        target_arch = "wasm32"
    ))
}
pub fn register(a: App) {
    day::on_open_files(move |files| {
        day::task(async move {
            for path in files {
                import(a, FileUrl::new(path)).await;
            }
        });
    });
}
pub fn open_command(a: App) -> Command {
    Command::new(id!(import_book), res::str::open_book_file(), move || {
        day::task(async move {
            if let Some(file) = open_file()
                .filter(res::str::format_epub().format(), &["epub"])
                .await
            {
                import(a, file).await;
            }
        });
    })
    .icon(crate::res::vectors::open__folder.symbol())
    .shortcut(Shortcut::primary("o"))
    .enabled(move || a.database.get().is_some() && !a.busy.get())
}
static IMPORTS: std::sync::LazyLock<async_lock::Semaphore> =
    std::sync::LazyLock::new(|| async_lock::Semaphore::new(1));
async fn import(a: App, file: FileUrl) {
    let _permit = IMPORTS.acquire().await;
    a.busy.set(true);
    match file.read_limited(64 * 1024 * 1024).await {
        Ok(bytes) => match a
            .import_book(bytes, None, &metadata::Metadata::default())
            .await
        {
            Ok(book) if separate_reader() => {
                a.busy.set(false);
                reader_window(a, book);
            }
            Ok(book) => a.open(book),
            Err(error) => a.error(error),
        },
        Err(e) => a.error(AppError::detail(res::str::book_import_failed, e)),
    }
}
pub fn reader_window(a: App, book: epub::Book) {
    if let Some(db) = a.database.get_untracked()
        && let Err(e) = db.opened(&book.id, now_ms() as i64)
    {
        a.error(e.to_string());
        return;
    }
    let key = format!("reader-{}", book.id);
    let title = book.title.clone();
    day::open_window(
        window().title(title).size(1000., 760.).key(key),
        move || {
            #[cfg(not(target_arch = "wasm32"))]
            Scope::current().on_cleanup(sync::flush);
            let reader_app = App {
                document_window: true,
                reader_open: Signal::new(None),
                reader_settings: Signal::new(false),
                book: Signal::new(None),
                ready: Signal::new(false),
                toc: Signal::new(0),
                position: Signal::new(String::new()),
                status: Signal::new(String::new()),
                busy: Signal::new(false),
                js: JsHandle::new(),
                reader_scope: Signal::new(None),
                ..a
            };
            reader_app.open(book);
            watch(reader_config, move |p, _| {
                if reader_app.ready.get_untracked() {
                    reader_app.eval(format!("stanza.configure({p})"));
                }
            });
            reader(reader_app)
        },
    );
}
