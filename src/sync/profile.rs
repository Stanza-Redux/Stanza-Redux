// SPDX-License-Identifier: GPL-2.0-or-later
use day_persistence::{DbError, RowChange, SqliteConnection, SqliteConnectionExt, Value};
use day_sync::{Application, BookmarkValue, Change, RecordKey, assets::AssetRef};
use serde::{Deserialize, Serialize};

pub const PROFILE: &str = "stanza-redux:library:1";
pub struct LibraryProfile;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum Field {
    Opened(i64),
    Catalog {
        title: String,
        author: String,
        added: i64,
    },
    Position {
        chapter: u32,
        millionths: u32,
    },
    Bookmark {
        chapter: u32,
        millionths: u32,
        title: String,
    },
    File {
        epub: AssetRef,
        metadata: AssetRef,
    },
}

fn bad() -> DbError {
    DbError::driver("stanza.sync.invalid_record")
}
fn text(s: &str) -> Value {
    Value::Text(s.into())
}
pub(super) fn book_id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn key(field: &str, book: &str, item: &str) -> RecordKey {
    RecordKey {
        model: PROFILE.into(),
        field: field.into(),
        key: if field == "bookmark" {
            item.into()
        } else {
            book.into()
        },
    }
}
fn coordinates(key: &RecordKey, value: &Field) -> Result<(String, String), DbError> {
    if key.model != PROFILE {
        return Err(bad());
    }
    let mut book = key.key.as_str();
    let mut item = "";
    let field = match value {
        Field::Opened(time) if *time >= 0 => "opened",
        Field::Catalog { .. } => "catalog",
        Field::Position { millionths, .. } if *millionths <= 1_000_000 => "position",
        Field::Bookmark {
            chapter,
            millionths,
            ..
        } if *millionths <= 1_000_000 => {
            book = key.key.split_once(':').ok_or_else(bad)?.0;
            if key.key != format!("{book}:{chapter}:{:.6}", f64::from(*millionths) / 1e6) {
                return Err(bad());
            }
            item = &key.key;
            "bookmark"
        }
        Field::File { epub, metadata }
            if epub.sha256 == book
                && epub
                    .file
                    .as_ref()
                    .is_none_or(|f| f.directory == "books" && crate::shelf::valid(&f.name))
                && metadata.file.as_ref().is_none_or(|f| {
                    f.directory == "stanza-redux-v1"
                        && f.name == format!("{}.json", metadata.sha256)
                })
                && epub.validate().is_ok()
                && metadata.validate().is_ok()
                && metadata.bytes <= crate::epub::RESOURCE_LIMIT =>
        {
            "file"
        }
        _ => return Err(bad()),
    };
    if !book_id(book) || key.field != field {
        return Err(bad());
    }
    Ok((book.into(), item.into()))
}

impl Application for LibraryProfile {
    fn profile(&self) -> &'static str {
        PROFILE
    }
    fn install(&self, c: &mut dyn SqliteConnection) -> Result<(), DbError> {
        c.execute_batch(include_str!("library.sql"))
    }
    fn before_import(&self, c: &mut dyn SqliteConnection) -> Result<(), DbError> {
        if c.query_one::<(i64,)>("SELECT 1 FROM stanza_sync_pending LIMIT 1", &[])?
            .is_some()
        {
            return Err(DbError::new(
                day_persistence::DbErrorKind::Busy,
                "stanza.sync.pending_local_edits",
            ));
        }
        Ok(())
    }
    fn before_freeze(&self, c: &mut dyn SqliteConnection) -> Result<(), DbError> {
        self.before_import(c)?;
        if c.query_one::<(i64,)>("SELECT 1 FROM stanza_sync_uploads UNION ALL SELECT 1 FROM stanza_sync_file_repairs r JOIN books b ON b.id=r.book LIMIT 1", &[])?.is_none() {
            Ok(())
        } else {
            Err(DbError::driver("stanza.sync.pending_uploads"))
        }
    }
    fn asset_references(&self, change: &Change) -> Result<Vec<AssetRef>, DbError> {
        self.validate(change)?;
        if let Some(v) = &change.value
            && let (_, Field::File { epub, metadata }) =
                RecordKey::decode(&change.id, v).map_err(|_| bad())?
        {
            return Ok(vec![epub, metadata]);
        }
        Ok(vec![])
    }
    fn capture(
        &self,
        c: &mut dyn SqliteConnection,
        _: &[RowChange],
    ) -> Result<Vec<Change>, DbError> {
        let mut changes = Vec::new();
        for (field, book, item, body) in c.query_as::<(String, String, String, Option<String>)>(
            "SELECT field,book,item,body FROM stanza_sync_pending",
            &[],
        )? {
            let key = key(&field, &book, &item);
            let value: Option<Field> = body
                .map(|body| serde_json::from_str(&body).map_err(|_| bad()))
                .transpose()?;
            changes.push(key.change(value.as_ref()).map_err(|_| bad())?);
        }
        c.execute_batch("DELETE FROM stanza_sync_pending")?;
        Ok(changes)
    }
    fn validate(&self, change: &Change) -> Result<(), DbError> {
        if let Some(v) = &change.value {
            let (key, body) = RecordKey::decode(&change.id, v).map_err(|_| bad())?;
            coordinates(&key, &body)?;
        }
        Ok(())
    }
    fn project(
        &self,
        c: &mut dyn SqliteConnection,
        id: &str,
        value: Option<&BookmarkValue>,
    ) -> Result<(), DbError> {
        c.execute_batch("UPDATE stanza_sync_control SET projecting=1")?;
        match value {
            Some(v) => {
                let (key, body) = RecordKey::decode(id, v).map_err(|_| bad())?;
                let (book, item) = coordinates(&key, &body)?;
                c.execute("INSERT INTO stanza_sync_values VALUES(?,?,?,?,?) ON CONFLICT(object) DO UPDATE SET body=excluded.body",&[text(id),text(&key.field),text(&book),text(&item),text(&v.title)])?;
                apply(c, &book, &item, &body)?;
                if matches!(body, Field::Catalog { .. }) {
                    for (item, body) in c.query_as::<(String, String)>(
                        "SELECT item,body FROM stanza_sync_values WHERE book=? AND field IN ('position','opened','bookmark')",
                        &[text(&book)],
                    )? {
                        apply(
                            c,
                            &book,
                            &item,
                            &serde_json::from_str(&body).map_err(|_| bad())?,
                        )?;
                    }
                }
            }
            None => {
                for (field, book, item) in c.query_as::<(String, String, String)>(
                    "SELECT field,book,item FROM stanza_sync_values WHERE object=?",
                    &[text(id)],
                )? {
                    let book = [text(&book)];
                    match field.as_str() {
                        "catalog" => {
                            c.execute("DELETE FROM books WHERE id=?", &book)?;
                            c.execute("DELETE FROM stanza_sync_uploads WHERE book=?", &book)?;
                        }
                        "opened" => {
                            c.execute("UPDATE books SET opened=0 WHERE id=?", &book)?;
                        }
                        "position" => {
                            c.execute("UPDATE books SET chapter=0,progress=0 WHERE id=?", &book)?;
                        }
                        "bookmark" => {
                            c.execute("DELETE FROM bookmarks WHERE id=?", &[text(&item)])?;
                        }
                        _ => {}
                    }
                }
                c.execute("DELETE FROM stanza_sync_values WHERE object=?", &[text(id)])?;
            }
        }
        c.execute_batch("UPDATE stanza_sync_control SET projecting=0")
    }
}
fn apply(
    c: &mut dyn SqliteConnection,
    book: &str,
    item: &str,
    body: &Field,
) -> Result<(), DbError> {
    if c.query_one::<(i64,)>(
        "SELECT 1 FROM stanza_sync_hidden WHERE book=?",
        &[text(book)],
    )?
    .is_some()
    {
        return Ok(());
    }
    match body {
        Field::Opened(time) => {
            c.execute(
                "UPDATE books SET opened=? WHERE id=?",
                &[Value::Int(*time), text(book)],
            )?;
        }
        Field::Catalog {
            title,
            author,
            added,
        } => {
            c.execute("INSERT INTO books(id,title,author,cover,added,chapter,progress,opened,genres,description,indexed) VALUES(?,?,?,NULL,?,0,0,0,'','',0) ON CONFLICT(id) DO UPDATE SET title=excluded.title,author=excluded.author,added=excluded.added",&[text(book),text(title),text(author),Value::Int(*added)])?;
        }
        Field::Position {
            chapter,
            millionths,
        } => {
            c.execute(
                "UPDATE books SET chapter=?,progress=? WHERE id=?",
                &[
                    Value::Int(i64::from(*chapter)),
                    Value::Real(f64::from(*millionths) / 1e6),
                    text(book),
                ],
            )?;
        }
        Field::Bookmark {
            chapter,
            millionths,
            title,
        } => {
            c.execute("INSERT INTO bookmarks(id,book,chapter,progress,title) SELECT ?,?,?,?,? WHERE EXISTS(SELECT 1 FROM books WHERE id=?) ON CONFLICT(id) DO UPDATE SET title=excluded.title",&[text(item),text(book),Value::Int(i64::from(*chapter)),Value::Real(f64::from(*millionths)/1e6),text(title),text(book)])?;
        }
        Field::File { .. } => {}
    }
    Ok(())
}
