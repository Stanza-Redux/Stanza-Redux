// SPDX-License-Identifier: GPL-2.0-or-later
//! Register EPUBs uploaded outside Stanza. Only a full sync scans the public collection.
//! A missing entry is never a deletion. Existing catalog references remain immutable.
use super::*;
use day_sync::{StoreErrorKind, documents::DocumentStore};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write as _,
};

const IMPORT_LIMIT: u64 = 64 * 1024 * 1024;
type Listing = Vec<(String, Option<String>)>;

pub(super) async fn scan(r: &Replica, dav: &WebDavStore) -> Result<bool> {
    let listing = match dav.index(&["books".into()]).await {
        Ok(files) => files,
        Err(e) if e.kind == StoreErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    discover(r, dav, listing).await
}

fn candidate(name: &str) -> bool {
    assets::valid_file_component(name)
        && name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("epub"))
}

pub(super) async fn discover(r: &Replica, dav: &dyn Store, mut listing: Listing) -> Result<bool> {
    listing.retain(|(name, _)| candidate(name));
    if listing.is_empty() {
        return Ok(false);
    }
    let (registered, inspected) = r
        .worker()
        .read(|db| {
            db.try_with_connection(|c| {
                let query = "SELECT json_extract(body,'$.File.epub.file.name') AS name
                             FROM stanza_sync_values WHERE field='file' AND name IS NOT NULL";
                let names = c
                    .query_as::<(String,)>(query, &[])?
                    .into_iter()
                    .map(|(name,)| name)
                    .collect::<BTreeSet<_>>();
                let inspected = c
                    .query_as::<(String, String)>(
                        "SELECT name,etag FROM stanza_sync_inspected",
                        &[],
                    )?
                    .into_iter()
                    .collect::<BTreeMap<_, _>>();
                Ok((names, inspected))
            })
        })
        .await?;
    listing.retain(|(name, tag)| {
        !registered.contains(name) && tag.as_ref().is_none_or(|t| inspected.get(name) != Some(t))
    });
    // If two aliases contain identical bytes, choose the same one across devices.
    listing.sort_unstable();
    let total = listing.len();
    let mut changed = false;
    let mut receipts = Vec::new();
    for (index, (name, etag)) in listing.into_iter().enumerate() {
        progress::set(Work::Transfer {
            direction: Direction::Download,
            book: name.clone(),
            title: name.clone(),
            index,
            total,
            bytes: 0,
            total_bytes: 0,
        });
        match inspect(r, dav, &name).await? {
            Inspection::Missing => continue,
            Inspection::Registered => changed = true,
            Inspection::Skipped => {}
        }
        if let Some(tag) = etag {
            receipts.push((name, tag));
        }
    }
    if !receipts.is_empty() {
        r.worker()
            .write(move |db| {
                db.try_with_connection(|c| {
                    for (name, tag) in receipts {
                        c.execute(
                            "INSERT OR REPLACE INTO stanza_sync_inspected VALUES(?,?)",
                            &[Value::Text(name), Value::Text(tag)],
                        )?;
                    }
                    Ok(())
                })
            })
            .await?;
    }
    Ok(changed)
}

// Include tombstones and unjournaled local changes. A second copy or a delayed server
// deletion must never reverse a removal. Explicit document imports can still restore it.
fn known(
    c: &mut dyn day_persistence::SqliteConnection,
    book: &str,
    object: &str,
) -> std::result::Result<bool, DbError> {
    Ok(c.query_one::<(i64,)>(
        "SELECT 1 FROM books WHERE id=?1
         UNION ALL SELECT 1 FROM stanza_sync_hidden WHERE book=?1
         UNION ALL SELECT 1 FROM stanza_sync_deletions WHERE book=?1
         UNION ALL SELECT 1 FROM stanza_sync_pending WHERE book=?1 AND field='catalog'
         UNION ALL SELECT 1 FROM _day_sync_candidates WHERE object=?2 LIMIT 1",
        &[Value::Text(book.into()), Value::Text(object.into())],
    )?
    .is_some())
}

enum Inspection {
    Missing,
    Skipped,
    Registered,
}

async fn inspect(r: &Replica, dav: &dyn Store, name: &str) -> Result<Inspection> {
    let mut stage = tempfile::NamedTempFile::new_in(day::app_temp_dir()).map_err(io)?;
    match dav
        .read_file(&["books".into()], name, stage.as_file_mut(), IMPORT_LIMIT)
        .await
    {
        Ok(true) => {}
        Ok(false) => return Ok(Inspection::Missing),
        Err(e) if e.kind == StoreErrorKind::Limit => return Ok(Inspection::Skipped),
        Err(e) => return Err(e.into()),
    }
    let mut file = stage.reopen().map_err(io)?;
    let bytes = file.metadata().map_err(io)?.len();
    let parsed = crate::covers::background(move || {
        let id = crate::shelf::digest(&mut file)?;
        Ok::<_, std::io::Error>(crate::epub::parse_verified_file(file, id).ok())
    })
    .await
    .map_err(|_| Error::Integrity)?
    .map_err(io)?;
    // An incomplete or unsupported drop should not block the other books.
    let Some(book) = parsed else {
        return Ok(Inspection::Skipped);
    };
    let id = book.id;
    let catalog = Field::Catalog {
        title: book.title.clone(),
        author: book.author,
        added: crate::now_ms() as i64,
    };
    let key = profile::key("catalog", &id, "");
    let object = match key.change(Some(&catalog)) {
        Ok(change) => change.id,
        Err(Error::Limit) => return Ok(Inspection::Skipped),
        Err(e) => return Err(e),
    };
    let check_id = id.clone();
    let check_object = object.clone();
    if r.worker()
        .read(move |db| db.try_with_connection(|c| known(c, &check_id, &check_object)))
        .await?
    {
        return Ok(Inspection::Skipped);
    }

    let details = serde_json::to_vec(&book.metadata).map_err(|_| Error::InvalidWire)?;
    if details.len() as u64 > crate::epub::RESOURCE_LIMIT {
        return Ok(Inspection::Skipped);
    }
    let epub = if crate::shelf::valid(name)
        && claim_name(dav, name.into(), &id).await?.as_deref() == Some(name)
    {
        // Refer to the exact bytes just read, without uploading or renaming the original.
        assets::AssetRef {
            bytes,
            sha256: id.clone(),
            manifest: None,
            file: Some(assets::AssetFile {
                directory: "books".into(),
                name: name.into(),
            }),
        }
    } else {
        // Retain compatibility with older replicas' filename rules and existing claims.
        publish_epub(
            dav,
            &id,
            &crate::shelf::name(&book.title, &id),
            stage.path(),
        )
        .await?
    };
    let mut json = tempfile::NamedTempFile::new_in(day::app_temp_dir()).map_err(io)?;
    json.write_all(&details).map_err(io)?;
    let metadata = publish_metadata(dav, json.path(), &crate::sha256_hex(&details)).await?;
    let catalog = serde_json::to_string(&catalog).map_err(|_| Error::InvalidWire)?;
    let file =
        serde_json::to_string(&Field::File { epub, metadata }).map_err(|_| Error::InvalidWire)?;

    // Publish both fields in a single local transaction. The normal projection and
    // description pass populate the library just as they do on the other devices.
    Ok(r.worker()
        .write(move |db| {
            db.try_with_connection(|c| {
                if known(c, &id, &object)? {
                    return Ok(Inspection::Skipped);
                }
                c.execute(
                    "INSERT INTO stanza_sync_pending VALUES('catalog',?1,'',?2),('file',?1,'',?3)",
                    &[Value::Text(id), Value::Text(catalog), Value::Text(file)],
                )?;
                Ok(Inspection::Registered)
            })
        })
        .await?)
}
