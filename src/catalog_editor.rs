// SPDX-License-Identifier: GPL-2.0-or-later
//! One editor for adding and updating catalog sources. Validation never mutates the library.
use crate::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, PartialEq)]
pub enum EditorRoute {
    Add,
    Edit(String),
}
impl Route for EditorRoute {
    fn key(&self) -> String {
        match self {
            Self::Add => "catalog-add".into(),
            Self::Edit(url) => format!("catalog-edit:{url}"),
        }
    }
    fn from_key(_: &str) -> Option<Self> {
        None
    }
    fn title(&self) -> String {
        match self {
            Self::Add => res::str::add_catalog().format(),
            Self::Edit(_) => res::str::edit_catalog().format(),
        }
    }
}

fn updated_catalogs(
    mut catalogs: Vec<opds::Link>,
    original: Option<&str>,
    url: String,
    title: String,
) -> Result<Vec<opds::Link>, AppError> {
    if catalogs
        .iter()
        .any(|c| c.url == url && Some(c.url.as_str()) != original)
    {
        return Err(AppError::new(res::str::catalog_exists));
    }
    let entry = opds::Link {
        url,
        title,
        ..Default::default()
    };
    if let Some(original) = original {
        let Some(index) = catalogs.iter().position(|c| c.url == original) else {
            return Err(AppError::new(res::str::catalog_invalid));
        };
        catalogs[index] = entry;
    } else {
        catalogs.push(entry);
    }
    Ok(catalogs)
}

pub fn view(a: App, route: EditorRoute) -> impl Piece {
    let original = match &route {
        EditorRoute::Add => None,
        EditorRoute::Edit(url) => Some(url.clone()),
    };
    let existing = original.as_ref().and_then(|url| {
        a.catalogs()
            .unwrap_or_default()
            .into_iter()
            .find(|c| &c.url == url)
    });
    let title = Signal::new(
        existing
            .as_ref()
            .map(|c| c.title.clone())
            .unwrap_or_default(),
    );
    let url = Signal::new(existing.as_ref().map(|c| c.url.clone()).unwrap_or_default());
    // Removal belongs with the catalog it removes; the manager's swipes and menus are faster
    // routes to the same thing.
    let removable = original.clone();
    let validated = Signal::new(None::<(String, opds::Feed)>);
    let busy = Signal::new(false);
    let error = Signal::new(String::new());
    let generation = Rc::new(Cell::new(0_u64));
    let task = Rc::new(RefCell::new(None::<day::TaskHandle>));
    let cancel = {
        let generation = generation.clone();
        let task = task.clone();
        move || {
            generation.set(generation.get().wrapping_add(1));
            if let Some(task) = task.borrow_mut().take() {
                task.abort()
            }
        }
    };
    let invalidate = cancel.clone();
    watch(
        move || url.get(),
        move |new, old| {
            // A native text field may echo a programmatic update or commit the same preview
            // on focus loss. Only a changed URL invalidates the validation request/result.
            if old == Some(new) {
                return;
            }
            invalidate();
            validated.set(None);
            error.set(String::new());
            busy.set(false);
        },
    );
    Scope::current().on_cleanup(cancel);
    let validate = move || {
        if let Some(task) = task.borrow_mut().take() {
            task.abort()
        }
        let request = generation.get().wrapping_add(1);
        generation.set(request);
        let address = match opds::resolve(url.get_untracked().trim(), "") {
            Ok(url) => url,
            Err(e) => {
                error.set(e.localized());
                return;
            }
        };
        let requested = url.get_untracked();
        let initial_title = title.get_untracked();
        busy.set(true);
        validated.set(None);
        error.set(String::new());
        let generation = generation.clone();
        *task.borrow_mut() = Some(day::task(async move {
            let result = browser::load_feed(address.clone()).await;
            if generation.get() != request || url.get_untracked() != requested {
                return;
            }
            busy.set(false);
            match result {
                Ok(feed) if feed.is_catalog => {
                    // Preserve a user-supplied title, including edits made during the request.
                    if initial_title.trim().is_empty() && title.get_untracked() == initial_title {
                        title.set(feed.title.clone());
                    }
                    validated.set(Some((address, feed)));
                }
                Ok(_) => error.set(res::str::catalog_invalid().format()),
                Err(e) => error.set(e.localized()),
            }
        }));
    };
    let save = move || {
        let Some((address, feed)) = validated.get_untracked() else {
            return;
        };
        if busy.get_untracked()
            || title.get_untracked().trim().is_empty()
            || opds::resolve(url.get_untracked().trim(), "").ok().as_ref() != Some(&address)
        {
            return;
        }
        let catalogs = match a.catalogs() {
            Ok(c) => c,
            Err(e) => {
                error.set(e.localized());
                return;
            }
        };
        match updated_catalogs(
            catalogs,
            original.as_deref(),
            address.clone(),
            title.get_untracked().trim().into(),
        ) {
            Ok(catalogs) => {
                let Some(db) = a.database.get_untracked() else {
                    error.set(res::str::database_unavailable().format());
                    return;
                };
                match db.save_catalogs(&catalogs) {
                    Ok(()) => {
                        a.catalog_editor.set(None);
                        if original.is_none() {
                            a.browse_validated(address, feed);
                        }
                    }
                    Err(e) => {
                        day::warn!("Catalog save failed: {e}");
                        error.set(AppError::from(e.to_string()).localized());
                    }
                }
            }
            Err(e) => error.set(e.localized()),
        }
    };
    let submit = validate.clone();
    column((
        row((
            button(res::str::cancel())
                .action(move || a.catalog_editor.set(None))
                .id(id!(catalog_editor_cancel)),
            spacer(),
            button(res::str::save())
                .action(save)
                .enabled(move || {
                    !busy.get() && validated.get().is_some() && !title.get().trim().is_empty()
                })
                .prominent()
                .id(id!(catalog_editor_save)),
        ))
        .spacing(Space::M)
        .padding(Space::L),
        scroll(
            column((
                label(route.title())
                    .font(Font::Title)
                    .weight(FontWeight::Bold)
                    .a11y(|x| x.role(Role::Heading(1))),
                form((
                    section((
                        // An address, typed as one: the URL keyboard, never capitalized or
                        // corrected; its Go key checks the catalog.
                        text_field(url)
                            .input_purpose(InputPurpose::Url)
                            .submit_label(SubmitLabel::Go)
                            .on_submit(submit)
                            .a11y(|x| x.label(res::str::catalog_url()))
                            .grow(Dimension::Width)
                            .id(id!(catalog_editor_url)),
                        row((
                            button(res::str::validate_catalog())
                                .action(validate)
                                .enabled(move || !busy.get() && !url.get().trim().is_empty())
                                .id(id!(catalog_editor_validate)),
                            when(
                                move || busy.get(),
                                move || {
                                    row((
                                        spinner().frame(20., 20.),
                                        label(res::str::catalog_validating())
                                            .font(Font::Footnote)
                                            .secondary(),
                                    ))
                                    .spacing(Space::S)
                                },
                            ),
                        ))
                        .spacing(Space::M),
                        when(
                            move || !error.get().is_empty(),
                            move || {
                                label(move || error.get())
                                    .font(Font::Footnote)
                                    .id(id!(catalog_editor_error))
                            },
                        ),
                    ))
                    .title(res::str::catalog_url()),
                    section((text_field(title)
                        .submit_label(SubmitLabel::Done)
                        .a11y(|x| x.label(res::str::catalog_name()))
                        .grow(Dimension::Width)
                        .id(id!(catalog_editor_title)),))
                    .title(res::str::catalog_name())
                    .footer(res::str::catalog_title_hint()),
                    when(
                        move || validated.get().is_some(),
                        move || {
                            let feed = validated
                                .get_untracked()
                                .expect("`when` builds this branch only while `validated` is set")
                                .1;
                            let counts = res::str::catalog_counts(res::str::CatalogCounts {
                                books: feed.book_count() as i64,
                                links: feed.link_count() as i64,
                            });
                            section((
                                label(res::str::catalog_validated())
                                    .font(Font::Headline)
                                    .id(id!(catalog_editor_valid)),
                                detail(res::str::catalog_title(), feed.title.clone()),
                                label(counts).font(Font::Subheadline).secondary(),
                                (!feed.description.is_empty())
                                    .then(|| label(feed.description.clone())),
                                (!feed.updated.is_empty()).then(|| {
                                    detail(res::str::catalog_updated(), published(&feed.updated))
                                }),
                            ))
                            .title(res::str::catalog_validation())
                        },
                    ),
                    removable.map(|url| {
                        section((button(res::str::remove_catalog())
                            .action(move || {
                                crate::browser::remove_catalog(a, &url);
                                a.catalog_editor.set(None);
                            })
                            .id(id!(catalog_editor_remove)),))
                    }),
                )),
            ))
            .spacing(Space::L)
            .align(HAlign::Leading)
            .padding(Insets {
                top: 0.,
                leading: 20.,
                bottom: 20.,
                trailing: 20.,
            }),
        )
        .grow(Dimension::Both),
    ))
    .max_width(640.)
    .grow(Dimension::Height)
    .id(id!(catalog_editor))
}

/// A caption over its value, the way a detail sheet lists facts.
fn detail<M>(caption: impl IntoText<M>, value: String) -> impl Piece {
    column((
        label(caption).font(Font::Footnote).secondary(),
        label(value),
    ))
    .spacing(Space::XS)
    .align(HAlign::Leading)
}

/// An Atom `updated` timestamp (`2026-10-20T12:07:36Z`) as the reader's own date; anything
/// unparseable is shown as the feed wrote it.
fn published(updated: &str) -> String {
    let date = updated.get(..10).unwrap_or_default();
    let mut parts = date.split('-').map(|p| p.parse::<i64>().ok());
    let (Some(Some(y)), Some(Some(m)), Some(Some(d))) = (parts.next(), parts.next(), parts.next())
    else {
        return updated.into();
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return updated.into();
    }
    // Days since 1970-01-01 in the proleptic Gregorian calendar (Howard Hinnant's
    // days_from_civil), read at noon so no offset moves the day.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    day::format_date(
        (days * 86_400 + 43_200) as f64,
        day::DateFields::YearMonthDay,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn catalog(url: &str) -> opds::Link {
        opds::Link {
            url: url.into(),
            title: url.into(),
            ..Default::default()
        }
    }
    #[test]
    fn updated_shows_as_a_date() {
        let noon = |epoch: f64| day::format_date(epoch, day::DateFields::YearMonthDay);
        assert_eq!(published("2026-10-20T12:07:36Z"), noon(1_792_497_600.));
        assert_eq!(published("1999-02-28"), noon(920_203_200.));
        for raw in ["soon", "2026-13-01T00:00:00Z", "2026-10"] {
            assert_eq!(published(raw), raw);
        }
    }
    #[test]
    fn editing_preserves_order_and_rejects_duplicates() {
        let updated = updated_catalogs(
            vec![catalog("https://one.test/"), catalog("https://two.test/")],
            Some("https://one.test/"),
            "https://new.test/".into(),
            "Renamed fixture".into(),
        )
        .unwrap();
        assert_eq!(updated[0].title, "Renamed fixture");
        assert_eq!(updated[1].url, "https://two.test/");
        assert!(
            updated_catalogs(
                updated.clone(),
                None,
                "https://new.test/".into(),
                "Duplicate fixture".into()
            )
            .is_err()
        );
        assert!(
            updated_catalogs(
                updated,
                Some("https://missing.test/"),
                "https://three.test/".into(),
                "Missing fixture".into()
            )
            .is_err()
        );
    }
    #[test]
    fn validation_distinguishes_catalogs_from_other_documents() {
        assert!(
            !opds::parse(
                br#"{"metadata":{"title":"Non-catalog fixture"}}"#,
                "https://example.org/"
            )
            .unwrap()
            .is_catalog
        );
        let feed = opds::parse(br#"{"metadata":{"title":"Catalog fixture","description":"Description fixture","modified":"2026-09-29"},"publications":[]}"#, "https://example.org/").unwrap();
        assert!(feed.is_catalog);
        assert_eq!(feed.description, "Description fixture");
        assert_eq!(feed.updated, "2026-09-29");
    }
}
