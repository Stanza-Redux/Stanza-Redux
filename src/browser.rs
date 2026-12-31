// SPDX-License-Identifier: GPL-2.0-or-later
//! Native catalog drill-down. Each pushed page owns its feed snapshot.
use crate::storage::CatalogRecordFields;
use crate::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
enum CatalogRequest {
    Feed(String),
    Search(opds::Link, String),
}
impl CatalogRequest {
    async fn load(self) -> Result<opds::Feed, AppError> {
        match self {
            Self::Feed(url) => load_feed(url).await,
            Self::Search(link, query) => {
                let template = if link.mime.contains("opensearch") {
                    let (bytes, url) = fetch_bytes(&link.url, 1024 * 1024).await?;
                    opds::open_search(&bytes, &url)?
                } else {
                    link.url
                };
                load_feed(opds::search_url(&template, &query)?).await
            }
        }
    }
}
#[derive(Clone)]
pub struct CatalogPage {
    id: u64,
    depth: usize,
    manager: bool,
    pub feed: Rc<opds::Feed>,
    /// The name of the link that opened this page. Catalogs often give every feed one title.
    label: String,
    pub publication: Option<opds::Publication>,
    loading: bool,
    failure: Option<AppError>,
    request: Option<day::TaskHandle>,
    retry: Option<CatalogRequest>,
}
impl PartialEq for CatalogPage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Route for CatalogPage {
    fn key(&self) -> String {
        self.id.to_string()
    }
    // Feeds are acquired asynchronously; arbitrary deep links cannot recreate cached pages.
    fn from_key(_: &str) -> Option<Self> {
        None
    }
    fn title(&self) -> String {
        if self.manager {
            return res::str::manage_catalogs().format();
        }
        match &self.publication {
            Some(p) => p.title.clone(),
            None if self.label.is_empty() => self.feed.title.clone(),
            None => self.label.clone(),
        }
    }
}
impl App {
    pub fn browse_validated(self, url: String, feed: opds::Feed) {
        self.url.set(url.clone());
        let title = feed.title.clone();
        self.load_catalog(true, false, title, CatalogRequest::Feed(url), async move {
            Ok(feed)
        });
    }
    pub fn browse_named(self, url: String, root: bool, title: String) {
        self.url.set(url.clone());
        self.load_catalog(
            root,
            false,
            title,
            CatalogRequest::Feed(url.clone()),
            async move { load_feed(url).await },
        );
    }
    fn load_catalog(
        self,
        root: bool,
        replace: bool,
        title: String,
        retry: CatalogRequest,
        load: impl std::future::Future<Output = Result<opds::Feed, AppError>> + 'static,
    ) {
        self.status.set(String::new());
        self.section.set(AppSection::Catalogs);
        let id = self.catalog_serial.get_untracked() + 1;
        self.catalog_serial.set(id);
        let depth = if root {
            1
        } else {
            self.catalog_path.get_untracked().len() + 1 - usize::from(replace)
        };
        let page = CatalogPage {
            id,
            depth,
            manager: false,
            feed: Rc::new(opds::Feed {
                title: title.clone(),
                ..Default::default()
            }),
            label: title,
            publication: None,
            loading: true,
            failure: None,
            request: None,
            retry: Some(retry),
        };
        // Push before I/O; the destination owns loading and its native Back stays usable.
        let mut path = if root {
            Vec::new()
        } else {
            self.catalog_path.get_untracked()
        };
        if replace {
            path.pop();
        }
        path.push(page);
        self.catalog_forward.set(Vec::new());
        self.catalog_path.set(path);
        let task = day::task(async move {
            let result = load.await;
            // Finishing an already-cancelled parse must never reinsert the destination.
            self.catalog_path.update(|path| {
                if let Some(page) = path.iter_mut().find(|page| page.id == id) {
                    page.loading = false;
                    page.request = None;
                    match result {
                        Ok(feed) => page.feed = Rc::new(feed),
                        Err(error) => page.failure = Some(error),
                    }
                }
            });
        });
        self.catalog_path.update(|path| {
            if let Some(page) = path.iter_mut().find(|page| page.id == id) {
                page.request = Some(task);
            }
        });
    }
    fn retry_catalog(self, id: u64) {
        let Some(page) = self
            .catalog_path
            .get_untracked()
            .last()
            .cloned()
            .filter(|p| p.id == id && !p.loading)
        else {
            return;
        };
        let Some(retry) = page.retry.clone() else {
            return;
        };
        self.load_catalog(false, true, page.title(), retry.clone(), retry.load());
    }
    pub fn catalog_step(self, forward: bool) {
        if self.reader_open.get_untracked().is_some() {
            return;
        }
        if forward {
            let mut redo = self.catalog_forward.get_untracked();
            if let Some(page) = redo.pop() {
                self.catalog_forward.set(redo);
                self.catalog_path.update(|p| p.push(page));
            }
        } else {
            self.catalog_path.update(|p| {
                p.pop();
            });
        }
    }
    pub fn select_publication(self, publication: opds::Publication) {
        if content_restrictions::publication_hidden(&publication) {
            return;
        }
        let id = self.catalog_serial.get_untracked() + 1;
        self.catalog_serial.set(id);
        self.catalog_forward.set(Vec::new());
        self.catalog_path.update(|p| {
            p.push(CatalogPage {
                id,
                depth: p.len() + 1,
                feed: Rc::new(opds::Feed::default()),
                label: String::new(),
                publication: Some(publication),
                manager: false,
                loading: false,
                failure: None,
                request: None,
                retry: None,
            })
        });
    }
    /// A facet refines the current destination instead of stacking another page above it.
    fn apply_facet(self, page_id: u64, url: String) {
        let Some(page) = self
            .catalog_path
            .get_untracked()
            .last()
            .cloned()
            .filter(|p| p.id == page_id && !p.loading)
        else {
            return;
        };
        let title = page.title();
        self.load_catalog(
            false,
            true,
            title,
            CatalogRequest::Feed(url.clone()),
            async move { load_feed(url).await },
        );
    }
    pub fn manage_catalogs(self) {
        let id = self.catalog_serial.get_untracked() + 1;
        self.catalog_serial.set(id);
        self.catalog_path.update(|p| {
            p.push(CatalogPage {
                id,
                depth: p.len() + 1,
                manager: true,
                feed: Rc::new(opds::Feed::default()),
                label: String::new(),
                publication: None,
                loading: false,
                failure: None,
                request: None,
                retry: None,
            })
        });
    }
    pub fn save_catalogs(self, next: Vec<opds::Link>) {
        if let Some(db) = self.database.get_untracked() {
            match db.save_catalogs(&next) {
                Ok(()) => {}
                Err(e) => self.error(e.to_string()),
            }
        }
    }
}
// Native back gestures and programmatic pops share the same path binding. Keep forward
// history outside page scopes so popping a page never loses the saved destination.
pub fn observe_path(a: App) {
    watch(
        move || a.catalog_path.get(),
        move |next, old| {
            if let Some(old) = old {
                for removed in old.iter().filter(|p| !next.iter().any(|n| n.id == p.id)) {
                    if let Some(task) = &removed.request {
                        task.abort();
                    }
                }
                if next.len() < old.len() && old.starts_with(next) {
                    a.catalog_forward.update(|f| {
                        f.extend(
                            old[next.len()..]
                                .iter()
                                .rev()
                                .filter(|p| !p.manager && !p.loading && p.failure.is_none())
                                .cloned(),
                        )
                    });
                }
            }
            a.catalog_focus.set(true);
            a.status.set(String::new());
        },
    );
}
/// Trackpad deltas are incremental, including inertial tails. One navigation per gesture.
#[derive(Default)]
pub struct HorizontalGesture {
    x: f64,
    y: f64,
    last: Option<u64>,
    fired: bool,
}
impl HorizontalGesture {
    pub fn update(&mut self, phase: DragPhase, x: f64, y: f64, now: u64) -> Option<bool> {
        if phase == DragPhase::Began
            || self
                .last
                .is_none_or(|t| now.saturating_sub(t) > 240 || now < t)
        {
            self.x = 0.;
            self.y = 0.;
            self.fired = false;
        }
        self.last = Some(now);
        self.x += x;
        self.y += y;
        if !self.fired && self.x.abs() > 70. && self.x.abs() > self.y.abs() * 1.5 {
            self.fired = true;
            return Some(self.x < 0.);
        }
        None
    }
}
pub fn view(a: App) -> impl Piece {
    let gesture = Rc::new(RefCell::new(HorizontalGesture::default()));
    // The tab owns the navigation controller directly: no padded page or hand-built
    // header around it. UIKit can extend this host under its floating tab bar.
    column((nav_stack(a.catalog_path, sources(a))
        .title(res::str::catalogs())
        .toolbar(move || {
            if a.catalog_path.get().is_empty() {
                catalog_actions(a, true, res::str::catalogs().format())
            } else {
                vec![]
            }
        })
        .destination(move |page: &CatalogPage| {
            let page_id = page.id;
            let depth = page.depth;
            if page.manager {
                manager(a)
                    .toolbar(move || {
                        let style = ManagerStyle::current();
                        let mut actions = title_action(res::str::manage_catalogs().format());
                        // Android's back arrow already closes the page; a Done there would
                        // only fold into the overflow menu.
                        if style != ManagerStyle::Touch {
                            actions.push(
                                toolbar_button(id!(catalog_manager_done), res::str::done())
                                    .placement(ToolbarPlacement::Primary)
                                    .action(move || a.catalog_step(false)),
                            );
                        }
                        // The desktops add from the bar under the list, the other phones
                        // from a floating button over it.
                        if style == ManagerStyle::Editing {
                            actions.push(
                                toolbar_button(id!(catalog_manager_add), res::str::add_catalog())
                                    .icon(crate::res::vectors::plus.symbol())
                                    .placement(ToolbarPlacement::Primary)
                                    .action(move || {
                                        a.catalog_editor.set(Some(catalog_editor::EditorRoute::Add))
                                    }),
                            );
                        }
                        actions
                    })
                    .any()
            } else {
                // The page's own search field (Mail's): submitting runs the catalog's search, and
                // its results take the list's place until the field is cleared.
                let query = Signal::new(String::new());
                let found = Signal::new(None::<Found>);
                let task = Rc::new(RefCell::new(None::<day::TaskHandle>));
                Scope::current().on_cleanup({
                    let task = task.clone();
                    move || {
                        if let Some(task) = task.borrow_mut().take() {
                            task.abort()
                        }
                    }
                });
                watch(move || query.get().trim().is_empty(), {
                    let task = task.clone();
                    move |empty, _| {
                        if *empty {
                            if let Some(task) = task.borrow_mut().take() {
                                task.abort()
                            }
                            found.set(None);
                        }
                    }
                });
                let submit = move |text: &str| {
                    let text = text.trim().to_owned();
                    let Some(link) = current(a, page_id).and_then(|p| p.feed.search.clone()) else {
                        return;
                    };
                    if text.is_empty() {
                        return;
                    }
                    if let Some(task) = task.borrow_mut().take() {
                        task.abort()
                    }
                    found.set(Some(Found::Searching));
                    let request = CatalogRequest::Search(link, text.clone());
                    *task.borrow_mut() = Some(day::task(async move {
                        let result = request.load().await;
                        found.set(Some(match result {
                            Ok(feed) => Found::Results(text, Rc::new(feed)),
                            Err(error) => Found::Failed(text, error),
                        }));
                    }));
                };
                let retry = submit.clone();
                // A page stays built while pages are pushed above it, so Back shows the same
                // list, at the same scroll position, without rebuilding it.
                when(
                    move || current(a, page_id).is_some_and(|p| p.loading),
                    move || {
                        loading_indicator()
                            .aligned(Alignment::Center)
                            .grow(Dimension::Both)
                    },
                )
                .otherwise(move || {
                    let Some(page) = current(a, page_id) else {
                        return spacer().any();
                    };
                    if let Some(error) = &page.failure {
                        return column((
                            spacer(),
                            label(error.localized())
                                .secondary()
                                .padding(Space::XL)
                                .id(id!(catalog_error)),
                            button(res::str::retry())
                                .prominent()
                                .action(move || a.retry_catalog(page_id))
                                .id(id!(catalog_retry)),
                            spacer(),
                        ))
                        .grow(Dimension::Both)
                        .any();
                    }
                    if let Some(publication) = page.publication {
                        scroll(crate::details(a, publication))
                            .overlay(loading(a, depth))
                            .any()
                    } else {
                        let retry = retry.clone();
                        when(
                            move || found.get().is_some(),
                            move || {
                                let retry = retry.clone();
                                // Each stage is its own view: the spinner gives way to the
                                // results (or the failure) when the search settles.
                                keyed(
                                    move || found.get().map(|f| f.stage()),
                                    move |_| {
                                        let retry = retry.clone();
                                        found_view(a, page_id, found, depth, retry)
                                    },
                                )
                            },
                        )
                        .otherwise(move || {
                            // Clearing a search returns to the latest snapshot, including any
                            // refresh or pagination since the destination first appeared.
                            let Some(page) = current(a, page_id) else {
                                return spacer().any();
                            };
                            results(a, page_id, page.feed.clone(), page.title(), depth, None).any()
                        })
                        .any()
                    }
                })
                .searchable(
                    Search::new(query)
                        .prompt(res::str::search())
                        .on_submit(submit)
                        .available(move || {
                            current(a, page_id).is_some_and(|p| {
                                !p.loading && p.publication.is_none() && p.feed.search.is_some()
                            })
                        }),
                )
                .toolbar(move || {
                    let Some(page) = current(a, page_id).filter(|_| {
                        a.catalog_path.get().last().is_some_and(|p| p.id == page_id)
                            && a.section.get() == AppSection::Catalogs
                            && a.reader_open.get().is_none()
                            && a.catalog_editor.get().is_none()
                    }) else {
                        return vec![];
                    };
                    let title = page.title();
                    if page.loading {
                        let mut entries = title_action(title);
                        entries.push(
                            toolbar_button(id!(catalog_cancel), res::str::cancel())
                                .icon(crate::res::vectors::xmark.symbol())
                                .placement(ToolbarPlacement::Primary)
                                .action(move || a.catalog_step(false)),
                        );
                        entries
                    } else {
                        let mut actions = catalog_actions(a, false, title);
                        if page.publication.is_none() && !page.feed.facets.is_empty() {
                            actions.push(facet_menu(a, page_id, &page.feed.facets));
                        }
                        actions
                    }
                })
                .any()
            }
        })
        .id(id!(catalog_stack))
        .grow(Dimension::Both),))
    .focusable()
    .focused(a.catalog_focus)
    .on_key(move |k| catalog_key(a, &k.key))
    .on_pan(move |p| {
        if let Some(forward) =
            gesture
                .borrow_mut()
                .update(p.phase, p.delta.x, p.delta.y, crate::now_ms())
        {
            a.catalog_step(forward)
        }
    })
    .id(id!(catalog_browser))
}
fn current(a: App, id: u64) -> Option<CatalogPage> {
    a.catalog_path.get().into_iter().find(|p| p.id == id)
}
fn title_action(title: String) -> Vec<ToolbarEntry> {
    if cfg!(feature = "uikit") {
        vec![toolbar_label(id!(catalog_heading), title).placement(ToolbarPlacement::Principal)]
    } else {
        vec![]
    }
}
fn catalog_actions(a: App, root: bool, title: String) -> Vec<ToolbarEntry> {
    if a.section.get() != AppSection::Catalogs
        || a.reader_open.get().is_some()
        || a.catalog_editor.get().is_some()
    {
        return vec![];
    }
    let mut actions = title_action(title);
    if root {
        actions.push(
            toolbar_button(id!(manage_catalogs), res::str::manage())
                .icon(crate::res::vectors::gearshape.symbol())
                .placement(ToolbarPlacement::Primary)
                .action(move || a.manage_catalogs()),
        );
    }
    // Adding a catalog belongs to the catalog list, not to the pages of one catalog.
    if root
        && cfg!(any(
            target_os = "ios",
            target_os = "android",
            target_env = "ohos",
            target_arch = "wasm32"
        ))
    {
        actions.push(
            toolbar_button(id!(add_opds_catalog), res::str::add_catalog())
                .icon(crate::res::vectors::plus.symbol())
                .placement(ToolbarPlacement::Secondary)
                .action(move || a.catalog_editor.set(Some(catalog_editor::EditorRoute::Add))),
        );
    }

    if !a.catalog_forward.get().is_empty() {
        actions.push(
            toolbar_button(id!(catalog_forward), res::str::forward())
                .icon(crate::res::vectors::chevron_forward.symbol())
                .placement(ToolbarPlacement::Secondary)
                .action(move || a.catalog_step(true)),
        );
    }
    actions
}
/// Facets are refinements of the current results, so they live in one pull-down rather than
/// in the list: each group is a submenu, and the facet that produced this feed is checked.
fn facet_menu(a: App, page_id: u64, facets: &[opds::FacetGroup]) -> ToolbarEntry {
    let item = |group: usize, index: usize, l: &opds::Link| {
        let url = l.url.clone();
        let label = match l.count {
            Some(n) => res::str::facet_count(res::str::FacetCount {
                count: day::format_decimal(n as f64, 0),
                facet: l.title.clone(),
            })
            .format(),
            None => l.title.clone(),
        };
        menu_item(label)
            .id(id!(catalog_facet, format!("{group}-{index}")))
            .checked(l.active)
            .action(move || a.apply_facet(page_id, url.clone()))
    };
    let entries = match facets {
        [only] if only.title.is_empty() => {
            let links = only.links.iter().enumerate();
            links.map(|(i, l)| item(0, i, l)).collect()
        }
        _ => facets
            .iter()
            .enumerate()
            .map(|(g, group)| {
                let links = group.links.iter().enumerate();
                sub_menu(
                    group.title.clone(),
                    links.map(|(i, l)| item(g, i, l)).collect(),
                )
            })
            .collect(),
    };
    toolbar_menu(id!(catalog_facets), res::str::sort_filter(), entries)
        .icon(crate::res::vectors::line_3_horizontal_decrease.symbol())
        .placement(ToolbarPlacement::Primary)
}
fn catalog_key(a: App, key: &day::Key) {
    match key {
        day::Key::ArrowLeft => a.catalog_step(false),
        day::Key::ArrowRight => a.catalog_step(true),
        _ => {}
    }
}
fn loading_indicator() -> impl Piece {
    column((spinner().frame(28., 28.), label(res::str::loading())))
        .spacing(Space::S)
        .id(id!(catalog_loading))
}
fn loading(a: App, depth: usize) -> impl Piece {
    when(
        move || a.busy.get() && a.catalog_path.get().len() == depth,
        move || loading_indicator().card(),
    )
}
fn sources(a: App) -> impl Piece {
    let Some(db) = a.database.get_untracked() else {
        return label(res::str::database_unavailable()).any();
    };
    let catalogs = db.catalog_query();
    let empty = catalogs.clone();
    column((
        when(
            move || empty.try_collect().is_ok_and(|rows| rows.is_empty()),
            move || {
                column((
                    label(res::str::catalog_empty()).secondary(),
                    button(res::str::add_catalog()).prominent().action(move || {
                        a.catalog_editor.set(Some(catalog_editor::EditorRoute::Add))
                    }),
                ))
                .spacing(Space::L)
                .padding(Space::XL)
            },
        ),
        list(catalogs, move |slot| {
            row((
                covers::favicon(move || opds::favicon_url(&slot.url().read())),
                column((
                    label(move || slot.title().read())
                        .font(Font::Headline)
                        .single_line(),
                    // A published default says what it offers; the reader's own show their host.
                    label(move || {
                        let description = slot.description().read();
                        if description.is_empty() {
                            opds::catalog_host(&slot.url().read())
                        } else {
                            description
                        }
                    })
                    .font(Font::Footnote)
                    .secondary()
                    .max_lines(2),
                ))
                .spacing(Space::XS)
                .align(HAlign::Leading)
                .grow(Dimension::Width),
                vector(res::vectors::chevron_forward)
                    .frame(12., 24.)
                    .decorative(),
            ))
            .align(VAlign::Center)
            .spacing(Space::M)
            .padding(Insets::symmetric(16., 6.))
            .context_menu(move || {
                let url = slot.url().read();
                vec![
                    menu_item(res::str::edit_catalog())
                        .icon(crate::res::vectors::pencil.symbol())
                        .id(id!(edit_opds_catalog))
                        .action(move || {
                            a.catalog_editor
                                .set(Some(catalog_editor::EditorRoute::Edit(url.clone())))
                        }),
                ]
            })
        })
        .row_height(RowHeight::Automatic)
        .on_select(move |catalog| {
            a.browse_named(catalog.url().read(), true, catalog.title().read());
        })
        .id(id!(catalog_sources))
        .grow(Dimension::Both),
    ))
    .grow(Dimension::Both)
    .overlay(loading(a, 0))
    .any()
}
#[derive(Clone)]
enum CatalogRow {
    Link(opds::Link),
    Shelf(opds::Group),
    Book(Box<opds::Publication>),
    More,
}
impl CatalogRow {
    fn genre(&self) -> String {
        match self {
            Self::Book(p) => p.metadata.subjects.join(" · "),
            _ => String::new(),
        }
    }
    fn cover(&self) -> String {
        match self {
            Self::Book(p) => content_restrictions::publication_cover(p),
            _ => String::new(),
        }
    }
    fn title(&self) -> String {
        match self {
            Self::Link(l) => l.title.clone(),
            Self::Book(p) => p.title.clone(),
            Self::Shelf(g) => g.title.clone(),
            Self::More => res::str::next_results().format(),
        }
    }
    fn subtitle(&self) -> String {
        match self {
            Self::Book(p) => p.author.clone(),
            Self::Link(l) => l.description.clone(),
            _ => String::new(),
        }
    }
    fn count(&self) -> String {
        match self {
            Self::Link(opds::Link { count: Some(n), .. }) => day::format_decimal(*n as f64, 0),
            _ => String::new(),
        }
    }
}
/// A grouped feed is a page of shelves. Its navigation links sit above them as buttons, and
/// any loose publications form one more shelf, so every row keeps the shelf height.
fn feed_rows(feed: &opds::Feed) -> Vec<CatalogRow> {
    if !feed.groups.is_empty() {
        let mut rows: Vec<CatalogRow> =
            feed.groups.iter().cloned().map(CatalogRow::Shelf).collect();
        if !feed.entries.is_empty() {
            rows.push(CatalogRow::Shelf(opds::Group {
                title: feed.title.clone(),
                total: None,
                more: feed.next.clone(),
                entries: feed.entries.clone(),
            }));
        }
        return rows;
    }
    let mut rows: Vec<CatalogRow> = feed
        .navigation
        .iter()
        .cloned()
        .map(CatalogRow::Link)
        .collect();
    rows.extend(
        feed.entries
            .iter()
            .cloned()
            .map(|p| CatalogRow::Book(Box::new(p))),
    );
    if feed.next.is_some() {
        rows.push(CatalogRow::More);
    }
    rows
}
fn row_visible(row: &CatalogRow) -> bool {
    match row {
        CatalogRow::Book(book) => !content_restrictions::publication_hidden(book),
        CatalogRow::Shelf(group) => {
            group.more.is_some()
                || group
                    .entries
                    .iter()
                    .any(|p| !content_restrictions::publication_hidden(p))
        }
        _ => true,
    }
}
/// The feed's size and any refinement already applied, such as "Sort By: Newest".
fn feed_summary(feed: &opds::Feed) -> String {
    let count = match feed.total {
        Some(n) => res::str::catalog_total(day::format_decimal(n as f64, 0)).format(),
        // Shelves hold samples; each shelf states its own size.
        None if !feed.groups.is_empty() => String::new(),
        None => res::str::catalog_counts(res::str::CatalogCounts {
            books: feed.book_count() as i64,
            links: feed.link_count() as i64,
        })
        .format(),
    };
    // The first facet of a group is its default (Any, or the catalog's usual order).
    let refinements: Vec<String> = feed
        .facets
        .iter()
        .filter_map(|g| {
            let i = g.links.iter().position(|l| l.active)?;
            (i > 0).then(|| {
                res::str::facet_choice(res::str::FacetChoice {
                    facet: g.links[i].title.clone(),
                    group: g.title.clone(),
                })
                .format()
            })
        })
        .collect();
    std::iter::once(count)
        .chain(refinements)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}
/// A page's search, from submission to results.
#[derive(Clone)]
enum Found {
    Searching,
    Results(String, Rc<opds::Feed>),
    Failed(String, AppError),
}
impl Found {
    fn stage(&self) -> u8 {
        match self {
            Self::Searching => 0,
            Self::Results(..) => 1,
            Self::Failed(..) => 2,
        }
    }
}

/// What a page shows in its list's place while its search field holds a query: the search
/// underway, its results (the catalog's own list, paging as it does), or why it failed.
fn found_view(
    a: App,
    page_id: u64,
    found: Signal<Option<Found>>,
    depth: usize,
    retry: impl Fn(&str) + 'static,
) -> AnyPiece {
    match found.get_untracked() {
        None | Some(Found::Searching) => loading_indicator()
            .aligned(Alignment::Center)
            .grow(Dimension::Both)
            .wrapper_id(id!(catalog_searching))
            .any(),
        Some(Found::Failed(query, error)) => column((
            spacer(),
            label(error.localized())
                .secondary()
                .padding(Space::XL)
                .id(id!(catalog_search_error)),
            button(res::str::retry())
                .prominent()
                .action(move || retry(&query))
                .id(id!(catalog_search_retry)),
            spacer(),
        ))
        .grow(Dimension::Both)
        .any(),
        Some(Found::Results(query, feed)) => {
            let title = res::str::search_results(query.as_str()).format();
            results(a, page_id, feed, title, depth, Some(query))
                .id(id!(catalog_search_results))
                .any()
        }
    }
}

/// Only the visible list owns its requests. A pull supersedes pagination, and
/// leaving the page or clearing a search cancels either kind of request.
#[derive(Clone)]
struct Results {
    app: App,
    page_id: u64,
    query: Option<String>,
    feed: Signal<Rc<opds::Feed>>,
    fetching_more: Signal<bool>,
    refreshing: Signal<bool>,
    task: Rc<RefCell<Option<day::TaskHandle>>>,
}

impl Results {
    fn new(app: App, page_id: u64, feed: Rc<opds::Feed>, query: Option<String>) -> Self {
        let task = Rc::new(RefCell::new(None::<day::TaskHandle>));
        Scope::current().on_cleanup({
            let task = task.clone();
            move || {
                if let Some(task) = task.borrow_mut().take() {
                    task.abort();
                }
            }
        });
        Self {
            app,
            page_id,
            query,
            feed: Signal::new(feed),
            fetching_more: Signal::new(false),
            refreshing: Signal::new(false),
            task,
        }
    }

    fn refresh(&self) {
        let request = current(self.app, self.page_id).and_then(|page| match &self.query {
            Some(query) => Some(CatalogRequest::Search(
                page.feed.search.clone()?,
                query.clone(),
            )),
            None => page.retry,
        });
        let Some(request) = request else {
            self.refreshing.set(false);
            return;
        };
        if let Some(task) = self.task.borrow_mut().take() {
            task.abort();
        }
        self.fetching_more.set(false);
        self.fetch(request, false);
    }

    fn load_more(&self) {
        if self.fetching_more.get_untracked() || self.refreshing.get_untracked() {
            return;
        }
        if let Some(url) = self.feed.get_untracked().next.clone() {
            self.fetching_more.set(true);
            self.fetch(CatalogRequest::Feed(url), true);
        }
    }

    fn fetch(&self, request: CatalogRequest, append: bool) {
        let Self {
            app,
            page_id,
            feed,
            fetching_more,
            refreshing,
            ..
        } = *self;
        let catalog = self.query.is_none();
        *self.task.borrow_mut() = Some(day::task(async move {
            let result = request.load().await;
            match result {
                Ok(page) => {
                    let updated = if append {
                        let mut previous = feed.get_untracked();
                        let merged = Rc::make_mut(&mut previous);
                        merged.entries.extend(page.entries);
                        merged.next = page.next;
                        previous
                    } else {
                        Rc::new(page)
                    };
                    feed.set(updated.clone());
                    // Keep the destination and native refresh control mounted. Back and
                    // Forward need the new feed, never a search result in its place.
                    if catalog {
                        app.catalog_path.update(|path| {
                            if let Some(page) = path.iter_mut().find(|page| page.id == page_id) {
                                page.feed = updated;
                            }
                        });
                    }
                }
                Err(error) => app.error(error),
            }
            if append {
                fetching_more.set(false);
            } else {
                refreshing.set(false);
            }
        }));
    }
}

fn results(
    a: App,
    page_id: u64,
    feed: Rc<opds::Feed>,
    title: String,
    depth: usize,
    query: Option<String>,
) -> impl Piece {
    let list_id = id!(catalog_list, format!("{depth}-{}", feed.title));
    let results = Results::new(a, page_id, feed, query);
    let feed = results.feed;
    let more_loading = results.fetching_more;
    let load_more = results.clone();
    let end_reached = results.clone();
    let list = list(
        items(
            move || {
                feed_rows(&feed.get())
                    .into_iter()
                    .enumerate()
                    .filter(|(_, row)| row_visible(row))
                    .collect::<Vec<_>>()
            },
            |(i, _): &(usize, CatalogRow)| *i,
        ),
        move |slot| {
            when(
                move || matches!(slot.get().1, CatalogRow::Shelf(_)),
                move || {
                    shelf(a, move || match slot.get().1 {
                        CatalogRow::Shelf(g) => g,
                        _ => opds::Group::default(),
                    })
                },
            )
            .otherwise(move || catalog_row(a, slot, more_loading))
        },
    )
    .on_select(move |i| match feed_rows(&feed.get_untracked()).get(i) {
        Some(CatalogRow::Link(l)) => a.browse_named(l.url.clone(), false, l.title.clone()),
        Some(CatalogRow::More) => load_more.load_more(),
        Some(CatalogRow::Book(p)) => a.select_publication((**p).clone()),
        // A shelf's books and its See All button handle their own taps.
        Some(CatalogRow::Shelf(_)) | None => {}
    })
    .row_height(RowHeight::Automatic)
    // About a dozen rows ahead of the end, the next page starts loading.
    .on_end_reached(800., move || end_reached.load_more());
    if cfg!(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos"
    )) {
        // Give the native refresh control one full-page scroll view. Its header
        // travels with the rows, including on short and empty catalogs.
        let list = list
            .header(move || results_header(a, feed, title.clone(), depth))
            .id(list_id);
        pull_to_refresh(results.refreshing, list)
            .on_refresh(move || results.refresh())
            .id(id!(catalog_pull_refresh, depth))
            .any()
    } else {
        column((
            results_header(a, feed, title, depth),
            list.id(list_id).grow(Dimension::Both),
        ))
        .grow(Dimension::Both)
        .overlay(loading(a, depth))
        .any()
    }
}

fn results_header(a: App, feed: Signal<Rc<opds::Feed>>, title: String, depth: usize) -> impl Piece {
    column((
        row((
            covers::favicon(move || feed.get().icon.clone()),
            column((
                label(title).font(Font::Headline).single_line(),
                label(move || feed_summary(&feed.get()))
                    .font(Font::Caption)
                    .secondary()
                    .id(id!(catalog_summary)),
                when(
                    move || !feed.get().description.is_empty(),
                    move || {
                        label(move || feed.get().description.clone())
                            .id(id!(catalog_description, depth))
                            .font(Font::Footnote)
                            .secondary()
                            .single_line()
                    },
                ),
            ))
            .align(HAlign::Leading)
            .spacing(Space::XS)
            .grow(Dimension::Width),
        ))
        .spacing(Space::M)
        .padding(Insets::symmetric(16., 6.)),
        when(
            move || {
                let feed = feed.get();
                !feed.groups.is_empty() && !feed.navigation.is_empty()
            },
            move || {
                scroll(
                    row((each(
                        items(
                            move || {
                                feed.get()
                                    .navigation
                                    .iter()
                                    .cloned()
                                    .enumerate()
                                    .collect::<Vec<_>>()
                            },
                            |(i, _): &(usize, opds::Link)| *i,
                        ),
                        move |link| {
                            button(move || link.get().1.title)
                                .bordered()
                                .action(move || {
                                    let l = link.get().1;
                                    a.browse_named(l.url, false, l.title)
                                })
                                .id(id!(catalog_nav, link.key()))
                        },
                    ),))
                    .spacing(Space::S)
                    .padding(Insets::symmetric(16., 0.)),
                )
                .horizontal()
                .height(44.)
            },
        ),
        when(
            move || !feed_rows(&feed.get()).iter().any(row_visible),
            || {
                label(res::str::catalog_no_results())
                    .secondary()
                    .padding(Space::XL)
                    .id(id!(catalog_empty))
            },
        ),
    ))
}
fn catalog_row(
    a: App,
    slot: ItemSlot<(usize, CatalogRow), usize>,
    more_loading: Signal<bool>,
) -> impl Piece {
    row((
        when(
            move || matches!(slot.get().1, CatalogRow::Book(_)),
            move || covers::view(move || slot.get().1.cover(), 46., 64.),
        )
        .otherwise(move || {
            vector(res::vectors::catalog_folder)
                .frame(28., 28.)
                .padding(9.)
                .background(Color::hex(0xeee8da))
                .corner_radius(12.)
                .decorative()
        }),
        column((
            label(move || {
                if matches!(slot.get().1, CatalogRow::More) && more_loading.get() {
                    res::str::loading().format()
                } else {
                    slot.get().1.title()
                }
            })
            .font(Font::Headline)
            .single_line(),
            when(
                move || !slot.get().1.subtitle().is_empty(),
                move || {
                    label(move || slot.get().1.subtitle())
                        .font(Font::Footnote)
                        .secondary()
                        .single_line()
                },
            ),
            when(
                move || !slot.get().1.genre().is_empty(),
                move || {
                    label(move || slot.get().1.genre())
                        .font(Font::Caption)
                        .secondary()
                        .single_line()
                },
            ),
        ))
        .spacing(Space::XS)
        .align(HAlign::Leading)
        .grow(Dimension::Width),
        when(
            move || match slot.get().1 {
                CatalogRow::Book(p) => a.local_edition(&p, None).is_some(),
                _ => false,
            },
            move || {
                label(res::str::in_library())
                    .font(Font::Caption)
                    .secondary()
                    .id_of(move || id!(catalog_owned, slot.key()))
            },
        ),
        label(move || slot.get().1.count())
            .font(Font::Footnote)
            .secondary(),
        vector(res::vectors::chevron_forward)
            .frame(12., 24.)
            .decorative(),
    ))
    .spacing(Space::M)
    .align(VAlign::Center)
    .padding(Insets::symmetric(16., 4.))
}
/// One group of a grouped feed: a heading with the shelf's size and See All, above a
/// horizontally scrolling row of covers.
fn shelf(a: App, group: impl Fn() -> opds::Group + Copy + 'static) -> impl Piece {
    column((
        row((
            column((
                label(move || group().title)
                    .font(Font::Title3)
                    .bold()
                    .single_line()
                    .a11y(|x| x.role(Role::Heading(2))),
                label(move || {
                    group()
                        .total
                        .map(|n| res::str::catalog_total(day::format_decimal(n as f64, 0)).format())
                        .unwrap_or_default()
                })
                .font(Font::Caption)
                .secondary(),
            ))
            .align(HAlign::Leading)
            .spacing(2.)
            .grow(Dimension::Both),
            when(
                move || group().more.is_some(),
                move || {
                    button(res::str::see_all())
                        .action(move || {
                            let g = group();
                            if let Some(url) = g.more {
                                a.browse_named(url, false, g.title)
                            }
                        })
                        .id_of(move || id!(shelf_see_all, group().title))
                },
            ),
        ))
        .spacing(Space::M)
        .padding(Insets::symmetric(16., 0.)),
        scroll(
            row((each(
                items(
                    move || {
                        group()
                            .entries
                            .into_iter()
                            .enumerate()
                            .filter(|(_, p)| !content_restrictions::publication_hidden(p))
                            .collect::<Vec<_>>()
                    },
                    |(i, p): &(usize, opds::Publication)| format!("{i}:{}", p.title),
                ),
                move |book| {
                    column((
                        covers::view(
                            move || content_restrictions::publication_cover(&book.get().1),
                            96.,
                            138.,
                        ),
                        label(move || book.get().1.title)
                            .font(Font::Footnote)
                            .single_line(),
                        label(move || book.get().1.author)
                            .font(Font::Caption)
                            .secondary()
                            .single_line(),
                        when(
                            move || a.local_edition(&book.get().1, None).is_some(),
                            || {
                                label(res::str::in_library())
                                    .font(Font::Caption)
                                    .secondary()
                                    .single_line()
                            },
                        ),
                    ))
                    .spacing(Space::XS)
                    .align(HAlign::Leading)
                    .width(96.)
                    .on_tap(move || a.select_publication(book.get().1))
                    // One element for the card: its title and author, and whether the library
                    // already has it.
                    .a11y(move |x| {
                        x.role(Role::Button)
                            .label(move || {
                                let p = book.get().1;
                                if p.author.trim().is_empty() {
                                    p.title
                                } else {
                                    res::str::book_by_author(res::str::BookByAuthor {
                                        title: p.title,
                                        author: p.author,
                                    })
                                    .format()
                                }
                            })
                            .value(move || {
                                if a.local_edition(&book.get().1, None).is_some() {
                                    res::str::in_library().format()
                                } else {
                                    String::new()
                                }
                            })
                    })
                    .id_of(move || id!(shelf_book, format!("{}-{}", group().title, book.get().0)))
                },
            ),))
            .spacing(Space::M)
            .align(VAlign::Top)
            .padding(Insets::symmetric(16., 0.)),
        )
        .horizontal()
        .height(202.),
    ))
    .spacing(Space::S)
    .padding(Insets::symmetric(0., 6.))
}
pub(crate) async fn load_feed(url: String) -> Result<opds::Feed, AppError> {
    let (bytes, final_url) = fetch_bytes(&url, 8 * 1024 * 1024).await?;
    covers::background(move || opds::parse(&bytes, &final_url))
        .await
        .map_err(AppError::from)?
}
/// How the catalog manager edits on this platform. iOS has the list editing mode (delete
/// controls, reorder grips); the other phones drag on a long press and, on Android, delete with a
/// swipe; the desktops and the web select a row and act on it from the bar under the list.
#[derive(Clone, Copy, PartialEq)]
enum ManagerStyle {
    Editing,
    Touch,
    Desktop,
}
impl ManagerStyle {
    fn current() -> Self {
        if capability(Cap::ListEditing) == Support::Native {
            Self::Editing
        } else if cfg!(any(target_os = "android", target_env = "ohos")) {
            Self::Touch
        } else {
            Self::Desktop
        }
    }
}
fn manager(a: App) -> impl Piece {
    let Some(db) = a.database.get_untracked() else {
        return label(res::str::database_unavailable()).any();
    };
    let style = ManagerStyle::current();
    let catalogs = db.catalog_query();
    // The desktop bar acts on the selected catalog, by URL so a reorder cannot retarget it.
    let selected = Signal::new(None::<String>);
    let present = catalogs.clone();
    let chosen = move || {
        let url = selected.get()?;
        present
            .try_collect()
            .ok()?
            .iter()
            .any(|c| c.url == url)
            .then_some(url)
    };
    let rows = list(catalogs, move |slot| {
        row((
            covers::favicon(move || opds::favicon_url(&slot.url().read())),
            column((
                label(move || slot.title().read())
                    .font(Font::Headline)
                    .single_line(),
                label(move || slot.url().read())
                    .font(Font::Footnote)
                    .secondary()
                    .single_line(),
            ))
            .spacing(3.)
            .align(HAlign::Leading)
            .grow(Dimension::Width),
            when(
                move || style != ManagerStyle::Desktop,
                move || {
                    vector(res::vectors::chevron_forward)
                        .frame(12., 24.)
                        .decorative()
                },
            ),
        ))
        .spacing(Space::M)
        .padding(Insets::symmetric(16., 10.))
        .context_menu(move || {
            let edit = slot.url().read();
            let remove = edit.clone();
            vec![
                menu_item(res::str::edit_catalog())
                    .icon(crate::res::vectors::pencil.symbol())
                    .id(id!(catalog_edit))
                    .action(move || edit_catalog(a, edit.clone())),
                menu_item(res::str::delete())
                    .icon(crate::res::vectors::trash.symbol())
                    .id(id!(catalog_remove))
                    .action(move || remove_catalog(a, &remove)),
            ]
        })
        // Recycled cells rebind to other catalogs, so the id follows the slot.
        .id_of(move || id!(catalog_row, slot.url().read()))
    })
    .row_height(RowHeight::Automatic)
    .reorderable(Reorder::new(move |from, to| {
        let mut c = match a.catalogs() {
            Ok(c) => c,
            Err(e) => return a.error(e),
        };
        if from < c.len() && to < c.len() {
            let moved = c.remove(from);
            c.insert(to, moved);
            a.save_catalogs(c);
        }
    }))
    .deletable(
        Delete::new(move |index| {
            let mut c = match a.catalogs() {
                Ok(c) => c,
                Err(e) => return a.error(e),
            };
            if index < c.len() {
                c.remove(index);
                a.save_catalogs(c);
            }
        })
        .label(res::str::delete()),
    )
    .editing(style == ManagerStyle::Editing)
    .on_selection(move |rows| selected.set(rows.first().map(|c| c.url().read())))
    .on_activate(move |c| edit_catalog(a, c.url().read()));
    // A desktop table draws its grid through the empty space below the rows as well.
    let rows = if style == ManagerStyle::Desktop {
        rows.no_separators()
    } else {
        rows.separators()
    };
    // macOS has no delete swipe but does have the two-finger row actions Mail uses.
    let swipes = capability(Cap::ListDelete) != Support::Native
        && capability(Cap::ListSwipeActions) == Support::Native;
    let rows = rows
        .apply_if(swipes, |rows| {
            rows.swipe_trailing(move |index| {
                vec![
                    swipe_action(res::str::delete())
                        .destructive()
                        .symbol(crate::res::vectors::trash.symbol())
                        .action(move || {
                            if let Some(c) = a.catalogs().ok().and_then(|c| c.get(index).cloned()) {
                                remove_catalog(a, &c.url);
                            }
                        }),
                ]
            })
        })
        .id(id!(catalog_manager_list))
        .grow(Dimension::Both);
    match style {
        ManagerStyle::Editing => rows.any(),
        // Material's add control for a list screen is the floating action button.
        ManagerStyle::Touch => column((
            rows.overlay_aligned(
                Alignment::BottomTrailing,
                button(res::str::add_catalog())
                    .icon(crate::res::vectors::plus.symbol())
                    .icon_only()
                    .prominent()
                    .action(move || a.catalog_editor.set(Some(catalog_editor::EditorRoute::Add)))
                    .id(id!(catalog_manager_fab))
                    .frame(56., 56.)
                    .padding(Space::L),
            )
            .grow(Dimension::Both),
            label(res::str::catalog_manager_touch_hint())
                .font(Font::Footnote)
                .secondary()
                .padding(Space::L),
        ))
        .grow(Dimension::Both)
        .any(),
        ManagerStyle::Desktop => {
            let chosen = Rc::new(chosen);
            let can_remove = chosen.clone();
            let can_edit = chosen.clone();
            let remove = chosen.clone();
            column((
                rows,
                divider(),
                row((
                    button(res::str::add_catalog())
                        .icon(crate::res::vectors::plus.symbol())
                        .icon_only()
                        .plain()
                        .action(move || {
                            a.catalog_editor.set(Some(catalog_editor::EditorRoute::Add))
                        })
                        .id(id!(catalog_manager_add)),
                    button(res::str::delete())
                        .icon(crate::res::vectors::minus.symbol())
                        .icon_only()
                        .plain()
                        .enabled(move || can_remove().is_some())
                        .action(move || {
                            if let Some(url) = remove() {
                                remove_catalog(a, &url);
                            }
                        })
                        .id(id!(catalog_manager_remove)),
                    button(res::str::edit_catalog())
                        .icon(crate::res::vectors::pencil.symbol())
                        .icon_only()
                        .plain()
                        .enabled(move || can_edit().is_some())
                        .action(move || {
                            if let Some(url) = chosen() {
                                edit_catalog(a, url);
                            }
                        })
                        .id(id!(catalog_manager_edit)),
                    label(res::str::catalog_manager_desktop_hint())
                        .font(Font::Footnote)
                        .secondary()
                        .single_line()
                        .grow(Dimension::Width),
                ))
                .spacing(6.)
                .padding(Insets::symmetric(12., 8.)),
            ))
            .grow(Dimension::Both)
            .any()
        }
    }
}
fn edit_catalog(a: App, url: String) {
    a.catalog_editor
        .set(Some(catalog_editor::EditorRoute::Edit(url)));
}
pub fn remove_catalog(a: App, url: &str) {
    let mut c = match a.catalogs() {
        Ok(c) => c,
        Err(e) => return a.error(e),
    };
    c.retain(|c| c.url != url);
    a.save_catalogs(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn horizontal_gesture_latches() {
        let mut g = HorizontalGesture::default();
        assert_eq!(g.update(DragPhase::Began, 2., 80., 0), None);
        assert_eq!(g.update(DragPhase::Changed, 15., 40., 0), None);
        assert_eq!(g.update(DragPhase::Began, -90., 2., 0), Some(true));
        assert_eq!(g.update(DragPhase::Changed, -100., 0., 0), None);
    }
}
