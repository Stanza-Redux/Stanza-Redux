// SPDX-License-Identifier: GPL-2.0-or-later
//! Stanza Redux: native OPDS browsing and offline EPUB reading with Readium CSS.
use day::prelude::*;
use day_piece_settings::prelude::*;
use day_piece_webview::{JsHandle, LinkPolicy};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::sync::Arc;
mod acquisition;
mod browser;
mod catalog_config;
mod content_restrictions;
mod covers;
mod default_catalogs;
pub mod error;
use error::AppError;
mod catalog_editor;
mod documents;
pub mod epub;
mod legacy;
mod library;
mod metadata;
pub mod opds;
mod read_aloud;
mod reader_resources;
#[cfg(not(target_arch = "wasm32"))]
mod shelf;
mod storage;
#[cfg(not(target_arch = "wasm32"))]
mod sync;
day::resources!();
day::routes! { enum ReaderRoute { Reading => "reading" } }
// A root section is always selected; an empty route must not orphan the library list.
day::routes! { enum AppSection { Library => "library", Catalogs => "catalogs", Settings => "settings" } }
day::day_start!(options: window(), root);
fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}
/// The window: the generated options carry the locale catalog, the localized title and the
/// version; the size is for desktop (phones fill the screen).
pub fn window() -> day::WindowOptions {
    res::window_options().size(1100., 800.)
}
pub fn sample_book() -> Result<Vec<u8>, AppError> {
    #[cfg(not(test))]
    {
        day::resource(res::assets::alice_epub)
            .map(|r| r.to_vec())
            .ok_or_else(|| AppError::new(res::str::sample_unavailable))
    }
    #[cfg(test)]
    {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("resource/assets")
                .join(res::assets::alice_epub.as_str()),
        )
        .map_err(|e| AppError::detail(res::str::sample_unavailable, e))
    }
}
async fn bundled_sample() -> Result<Vec<u8>, AppError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        sample_book()
    }
    #[cfg(target_arch = "wasm32")]
    {
        // Web bundles deploy generated AssetName paths under the host's assets/data directory.
        let response = day_part_http::Client::builder()
            .build()
            .send_future(day_part_http::Request::get(format!(
                "assets/data/{}",
                res::assets::alice_epub.as_str()
            )))
            .await
            .map_err(|e| AppError::detail(res::str::sample_unavailable, e))?;
        if response.status() != 200 {
            return Err(AppError::new(res::str::sample_unavailable));
        }
        let mut body = response.into_body();
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next().await {
            bytes.extend(chunk.map_err(|e| AppError::detail(res::str::sample_unavailable, e))?);
        }
        Ok(bytes)
    }
}
// Gutenberg requires an identifiable client and a contact URL.
pub const USER_AGENT: &str = concat!(
    "Stanza-Redux/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/Stanza-Redux/Stanza-Redux)"
);
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
struct Saved {
    id: String,
    title: String,
    author: String,
    #[serde(default)]
    cover: Option<String>,
}
pref_enum! {
    /// The reader typeface. The bridge takes its position in `ALL` (reader.js `FONTS`).
    enum ReaderFont {
        Serif = "serif",
        Sans = "sans",
        Mono = "mono",
        Montserrat = "montserrat",
        NotoSans = "noto-sans",
        NotoSerif = "noto-serif",
        Literata = "literata",
        Atkinson = "atkinson-hyperlegible-next",
        Themed = "theme",
    }
}
pref_enum! {
    /// The reader's colors, including the app's effective light or dark appearance.
    enum ReaderTheme {
        Light = "light",
        Sepia = "sepia",
        Dark = "dark",
        Custom = "custom",
        FollowApp = "app",
        Paper = "paper",
        Quiet = "quiet",
        Sage = "sage",
        SolarizedLight = "solarized-light",
        SolarizedDark = "solarized-dark",
        GruvboxLight = "gruvbox-light",
        GruvboxDark = "gruvbox-dark",
        Nord = "nord",
    }
}
pref_enum! {
    /// The reading layout. Keep the existing stored values for paged modes.
    enum ReadingMode {
        Auto = "auto",
        One = "1",
        Two = "2",
        Scrolling = "scrolling",
    }
}
impl ReaderTheme {
    /// Paper, ink and typeface for named reading presets. Manual color wells are independent.
    fn preset(self) -> Option<(u32, u32, ReaderFont)> {
        match self {
            Self::Paper => Some((0xf8f5ec, 0x302d27, ReaderFont::Literata)),
            Self::Quiet => Some((0xdedfe1, 0x303238, ReaderFont::Atkinson)),
            Self::Sage => Some((0xe2eadb, 0x26372b, ReaderFont::NotoSerif)),
            Self::SolarizedLight => Some((0xfdf6e3, 0x40565d, ReaderFont::Literata)),
            Self::SolarizedDark => Some((0x002b36, 0xa3b6b6, ReaderFont::Literata)),
            Self::GruvboxLight => Some((0xfbf1c7, 0x3c3836, ReaderFont::NotoSerif)),
            Self::GruvboxDark => Some((0x282828, 0xebdbb2, ReaderFont::NotoSerif)),
            Self::Nord => Some((0x2e3440, 0xe5e9f0, ReaderFont::Atkinson)),
            Self::Light | Self::Sepia | Self::Dark | Self::Custom | Self::FollowApp => None,
        }
    }
}
const DEFAULT_PAPER: &str = "#f4ead6";
const DEFAULT_INK: &str = "#30343b";
// The reader settings, one persisted value each (docs/settings.md in day). Every write lands in
// the platform store and in the signal the rows and the reader bridge read.
static FONT_SIZE: Pref<f64> = Pref::new("stanza.size", || 20.);
static LINE_HEIGHT: Pref<f64> = Pref::new("stanza.line", || 1.6);
static MARGINS: Pref<f64> = Pref::new("stanza.margin", || 24.);
/// Space above and below the text, each a share of the window's height: 0.25 leaves the text
/// the middle half. The default clears the reader's bars on a phone held upright.
static VERTICAL_MARGIN: Pref<f64> = Pref::new("stanza.vertical_margin", || 0.15);
static PARAGRAPH_SPACING: Pref<f64> = Pref::new("stanza.paragraph_spacing", || 0.6);
static FONT: Pref<ReaderFont> = Pref::new("stanza.font", || ReaderFont::Themed);
static THEME: Pref<ReaderTheme> = Pref::new("stanza.theme", || ReaderTheme::FollowApp);
static READING_MODE: Pref<ReadingMode> = Pref::new("stanza.columns", || ReadingMode::Auto);
static PAPER: Pref<String> = Pref::new("stanza.paper", || DEFAULT_PAPER.into());
static INK: Pref<String> = Pref::new("stanza.ink", || DEFAULT_INK.into());
static READ_ALOUD_SPEED: Pref<f64> = Pref::new("stanza.read_aloud_speed", || 1.0);
static LINE_GUIDE: Pref<bool> = Pref::new("stanza.line_guide", || false);
static JUSTIFIED: Pref<bool> = Pref::new("stanza.justified", || false);
static HYPHENATION: Pref<bool> = Pref::new("stanza.hyphenation", || true);
/// Hide the system status bar while a book is open (phones and tablets).
static HIDE_STATUS_BAR: Pref<bool> = Pref::new("stanza.hide_status_bar", || false);
/// A tap on the left edge turns forward, like the right edge, instead of back.
static LEFT_TAP_ADVANCES: Pref<bool> = Pref::new("stanza.left_tap_advances", || false);
/// The book a reader had open when the app left the foreground, on the phones and tablets; see
/// [`reopen_last_book`]. Not a setting: no row shows it.
static REOPEN_BOOK: Pref<String> = Pref::new("stanza.reopen_book", String::new);

thread_local! {
    /// The installed settings handle, for the reader's sheet (`App` stays `Copy`).
    static PREFS: RefCell<Option<Prefs>> = const { RefCell::new(None) };
}

fn position<T: PartialEq>(all: &[T], value: &T) -> usize {
    all.iter().position(|v| v == value).unwrap_or(0)
}

/// A `#rrggbb` setting as the packed integer the bridge's stylesheet takes.
fn rgb_u32(hex: &str, fallback: &str) -> u32 {
    let c = Color::parse(hex)
        .or_else(|| Color::parse(fallback))
        .unwrap_or(Color::BLACK);
    let q = |v: f64| (v.clamp(0., 1.) * 255.).round() as u32;
    q(c.r) << 16 | q(c.g) << 8 | q(c.b)
}

/// The preferences object the reader bridge takes (`stanza.load`, `stanza.configure`). Every
/// read is tracked, so a watcher over it runs again when any setting changes.
fn reader_config() -> serde_json::Value {
    // Reading the reactive appearance here also updates an already-open reader
    // when the platform switches appearance while the app follows the system.
    let theme = match THEME.get() {
        ReaderTheme::FollowApp if day::dark_mode() => ReaderTheme::Dark,
        ReaderTheme::FollowApp => ReaderTheme::Light,
        explicit => explicit,
    };
    let preset = theme.preset();
    let font = match FONT.get() {
        ReaderFont::Themed => preset.map_or(ReaderFont::Serif, |(_, _, font)| font),
        manual => manual,
    };
    let (paper, ink) = preset.map_or_else(
        || {
            (
                rgb_u32(&PAPER.get(), DEFAULT_PAPER),
                rgb_u32(&INK.get(), DEFAULT_INK),
            )
        },
        |(paper, ink, _)| (paper, ink),
    );
    serde_json::json!({
        "size": FONT_SIZE.get(),
        "line": LINE_HEIGHT.get(),
        "margin": MARGINS.get(),
        "vertical_margin": VERTICAL_MARGIN.get(),
        "paragraph_spacing": PARAGRAPH_SPACING.get(),
        "font": position(ReaderFont::ALL, &font),
        "theme": if preset.is_some() { position(ReaderTheme::ALL, &ReaderTheme::Custom) } else { position(ReaderTheme::ALL, &theme) },
        "columns": match READING_MODE.get() { ReadingMode::Auto => 0, ReadingMode::One => 1, ReadingMode::Two => 2, ReadingMode::Scrolling => 3 },
        "paper": paper,
        "ink": ink,
        "speech_rate": READ_ALOUD_SPEED.get(),
        "line_guide": LINE_GUIDE.get(),
        "justified": JUSTIFIED.get(),
        "hyphenation": HYPHENATION.get(),
        "hide_status_bar": HIDE_STATUS_BAR.get(),
        "left_tap_advances": LEFT_TAP_ADVANCES.get(),
    })
}

fn read_aloud_settings() -> Option<Section> {
    #[cfg(stanza_speech_rate)]
    if read_aloud::capability() != "none" {
        return Some(
            Section::new().row(
                rows::slider(&READ_ALOUD_SPEED, res::str::read_aloud_speed(), 0.5..=2.0)
                    .step(0.25)
                    .value_text(|rate| day::format_percent(rate, 0))
                    .id(id!(read_aloud_speed)),
            ),
        );
    }
    None
}

/// Settings and About (docs/settings.md in day): Appearance and Language from Day's catalog, the
/// reader settings as three groups, the app's name and version from Day.toml. On the desktops
/// this adds the Settings… and About menu items and their windows; the Settings section shows
/// the same pages everywhere, and the reader's sheet opens the reading form.
fn install_preferences() -> Prefs {
    let custom = Signal::global(THEME.get_untracked() == ReaderTheme::Custom);
    watch(
        move || THEME.get(),
        move |t, _| custom.set_if_changed(*t == ReaderTheme::Custom),
    );
    let decimal = |v: f64| day::format_decimal(v, 1);
    let whole = |v: f64| day::format_decimal(v, 0);
    let percent = |v: f64| day::format_percent(v, 0);
    let theme_and_mode = Section::new()
        .row(theme_row())
        .row(
            rows::choice(
                &READING_MODE,
                res::str::reading_mode(),
                [
                    (ReadingMode::Auto, res::str::column_auto()),
                    (ReadingMode::One, res::str::column_one()),
                    (ReadingMode::Two, res::str::column_two()),
                    (ReadingMode::Scrolling, res::str::mode_scrolling()),
                ],
            )
            .id(id!(reader_columns)),
        )
        .footer(res::str::reading_mode_hint());
    let reading = [
        Section::new()
            .title(res::str::typography())
            .row(
                rows::choice(
                    &FONT,
                    res::str::font(),
                    [
                        (ReaderFont::Themed, res::str::font_theme_default()),
                        (ReaderFont::Serif, res::str::serif()),
                        (ReaderFont::Sans, res::str::sans()),
                        (ReaderFont::Mono, res::str::mono()),
                        (ReaderFont::Montserrat, res::str::font_montserrat()),
                        (ReaderFont::NotoSans, res::str::font_noto_sans()),
                        (ReaderFont::NotoSerif, res::str::font_noto_serif()),
                        (ReaderFont::Literata, res::str::font_literata()),
                        (ReaderFont::Atkinson, res::str::font_atkinson()),
                    ],
                )
                .id(id!(reader_font)),
            )
            .row(
                rows::slider(&FONT_SIZE, res::str::font_size(), 12.0..=40.0)
                    .step(1.)
                    .value_text(whole)
                    .id(id!(font_size)),
            )
            .row(
                rows::slider(&LINE_HEIGHT, res::str::line_height(), 1.0..=2.4)
                    .step(0.1)
                    .value_text(decimal)
                    .id(id!(line_height)),
            )
            .row(rows::toggle(&JUSTIFIED, res::str::justified()).id(id!(reader_justified)))
            .row(rows::toggle(&HYPHENATION, res::str::hyphenation()).id(id!(reader_hyphenation))),
        Section::new()
            .title(res::str::page_layout())
            .row(
                rows::slider(&MARGINS, res::str::margins(), 8.0..=64.0)
                    .step(2.)
                    .value_text(whole)
                    .id(id!(margins)),
            )
            .row(
                rows::slider(&VERTICAL_MARGIN, res::str::vertical_margin(), 0.0..=0.25)
                    .step(0.01)
                    .value_text(percent)
                    .id(id!(vertical_margin)),
            )
            .row(
                rows::slider(&PARAGRAPH_SPACING, res::str::paragraph_spacing(), 0.0..=2.0)
                    .step(0.1)
                    .value_text(decimal)
                    .id(id!(paragraph_spacing)),
            )
            .row(rows::toggle(&LINE_GUIDE, res::str::line_guide()).id(id!(reader_line_guide)))
            .footer(|| {
                if READING_MODE.get() == ReadingMode::Scrolling {
                    res::str::scrolling_guide_hint()
                } else {
                    res::str::line_guide_hint()
                }
                .format()
            }),
    ];
    let prefs = Preferences::new()
        // Wide enough for a slider, its value and a translated title on one line.
        .window_size(640., 760.)
        .about(
            About::from_manifest()
                .link(day::tr("day-about-website"), "https://stanza-redux.app")
                .link(
                    day::tr("day-about-source"),
                    "https://github.com/Stanza-Redux/Stanza-Redux",
                ),
        )
        .group(general_group(res::locales::ALL))
        .group(
            // Keep one scrolling form for the reader sheet, including its theme controls.
            Group::new("reader", res::str::settings_reading())
                .icon(res::vectors::prefs_reading)
                .section(theme_and_mode.clone())
                .sections_with(move || {
                    custom_colors(custom)
                        .into_iter()
                        .chain(reading.iter().cloned())
                        .chain(read_aloud_settings())
                        .collect()
                }),
        )
        .group(
            Group::new("theme", res::str::settings_reader_theme())
                .icon(res::vectors::prefs_theme)
                .section(theme_and_mode)
                .sections_with(move || custom_colors(custom).into_iter().collect()),
        )
        .group(
            Group::new("controls", res::str::settings_controls())
                .icon(res::vectors::prefs_controls)
                // Only where the platform has a status bar to hide (phones and tablets).
                .row(
                    rows::toggle(&HIDE_STATUS_BAR, res::str::hide_status_bar())
                        .id(id!(reader_hide_status_bar))
                        .requires(Cap::StatusBarHidden),
                )
                .row(
                    rows::toggle(&LEFT_TAP_ADVANCES, res::str::left_tap_advances())
                        .id(id!(reader_left_tap_advances)),
                ),
        );
    #[cfg(not(target_arch = "wasm32"))]
    let prefs = prefs.group(sync::settings_group());
    // The App Fair group: about the project, the donation link, the other App Fair apps.
    let prefs = prefs.provider(&day_piece_appfair::APP_FAIR).install();
    PREFS.with(|p| *p.borrow_mut() = Some(prefs.clone()));
    prefs
}

fn theme_row() -> Row {
    // Use a menu so every theme fits on a phone.
    rows::choice(
        &THEME,
        res::str::theme(),
        [
            (ReaderTheme::FollowApp, res::str::theme_default()),
            (ReaderTheme::Light, res::str::light()),
            (ReaderTheme::Dark, res::str::dark()),
            (ReaderTheme::Sepia, res::str::sepia()),
            (ReaderTheme::Paper, res::str::theme_paper()),
            (ReaderTheme::Quiet, res::str::theme_quiet()),
            (ReaderTheme::Sage, res::str::theme_sage()),
            (
                ReaderTheme::SolarizedLight,
                res::str::theme_solarized_light(),
            ),
            (ReaderTheme::SolarizedDark, res::str::theme_solarized_dark()),
            (ReaderTheme::GruvboxLight, res::str::theme_gruvbox_light()),
            (ReaderTheme::GruvboxDark, res::str::theme_gruvbox_dark()),
            (ReaderTheme::Nord, res::str::theme_nord()),
            (ReaderTheme::Custom, res::str::custom()),
        ],
    )
    .id(id!(reader_theme))
}

fn custom_colors(custom: Signal<bool>) -> Option<Section> {
    custom.get().then(|| {
        Section::new()
            .row(color_row(
                &PAPER,
                || res::str::paper_color().format(),
                id!(paper_color),
            ))
            .row(color_row(
                &INK,
                || res::str::ink_color().format(),
                id!(ink_color),
            ))
    })
}

/// A color well bound to a stored `#rrggbb` setting.
fn color_row(pref: &'static Pref<String>, title: fn() -> String, id: ElementId) -> Row {
    rows::custom(move || {
        let id = id.clone();
        let parse = |hex: &str| Color::parse(hex).map(|c| Color::rgb(c.r, c.g, c.b));
        let fallback = parse(&pref.default()).unwrap_or(Color::BLACK);
        let color = Signal::new(parse(&pref.get_untracked()).unwrap_or(fallback));
        // Two-way: a pick writes the setting; a write from elsewhere (a reset) moves the well.
        watch(
            move || color.get(),
            move |c, _| {
                let hex = Color::rgb(c.r, c.g, c.b).to_hex_string();
                if pref.get_untracked() != hex {
                    pref.set(hex);
                }
            },
        );
        watch(
            move || pref.get(),
            move |hex, _| {
                if let Some(c) = parse(hex) {
                    color.set_if_changed(c);
                }
            },
        );
        row((
            label(title).grow(Dimension::Width),
            day::colorpicker::color_picker(color)
                .id(id)
                .a11y(move |x| x.label(title)),
        ))
        .spacing(Space::M)
        .height(48.)
    })
}

/// Keep a single settings table inside the sheet’s scroll view.
fn reader_settings_sheet() -> Option<impl Piece> {
    PREFS.with(|p| {
        p.borrow().as_ref().map(|prefs| {
            scroll(prefs.group_body("reader"))
                .id(id!(reader_settings_scroll))
                .grow(Dimension::Both)
        })
    })
}

// Mark nonempty libraries too: deleting the last book must not recreate the sample.
async fn seed_library(db: &storage::Library) -> Result<(), AppError> {
    if db
        .imported("starter-book-v1")
        .map_err(|e| AppError::from(e.to_string()))?
    {
        return Ok(());
    }
    if db
        .try_books()
        .map_err(|e| AppError::from(e.to_string()))?
        .is_empty()
    {
        let bytes = bundled_sample().await?;
        let (bytes, book) = covers::background(move || {
            let book = epub::parse(&bytes);
            (bytes, book)
        })
        .await
        .map_err(AppError::from)?;
        // Another import may have completed while the bundled book was being parsed.
        if db
            .try_books()
            .map_err(|e| AppError::from(e.to_string()))?
            .is_empty()
        {
            storage::store_book(db, &book?, bytes).await?;
        }
    }
    db.mark_imported("starter-book-v1")
        .map_err(|e| AppError::from(e.to_string()))
}

#[derive(Clone, Copy)]
struct App {
    document_window: bool,
    database: Signal<Option<storage::Library>>,
    section: Signal<AppSection>,
    reader_open: Signal<Option<ReaderRoute>>,
    reader_settings: Signal<bool>,
    library_query: Signal<String>,
    url: Signal<String>,
    catalog_path: Signal<Vec<browser::CatalogPage>>,
    catalog_forward: Signal<Vec<browser::CatalogPage>>,
    catalog_serial: Signal<u64>,
    catalog_focus: Signal<bool>,
    catalog_editor: Signal<Option<catalog_editor::EditorRoute>>,
    library_path: Signal<Vec<library::Page>>,
    library_selection: Signal<Option<Saved>>,
    book: Signal<Option<Arc<epub::Book>>>,
    status: Signal<String>,
    busy: Signal<bool>,
    catalog_books: Option<Memo<acquisition::BookIndex>>,
    download: Signal<Option<acquisition::Download>>,
    download_task: Signal<Option<day::TaskHandle>>,
    js: JsHandle,
    reader_scope: Signal<Option<Scope>>,
    ready: Signal<bool>,
    position: Signal<String>,
    toc: Signal<usize>,
}
/// A JSON value the earlier Day prototype left in `day::prefs`, for the one-time library import
/// (`storage::Library::import_preferences`).
fn saved<T: serde::de::DeserializeOwned + Default>(key: &str) -> T {
    day::prefs::get(key)
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
impl App {
    fn catalogs(self) -> Result<Vec<opds::Link>, AppError> {
        self.database
            .get_untracked()
            .ok_or_else(|| AppError::new(res::str::database_unavailable))?
            .try_catalogs()
            .map_err(|e| AppError::from(e.to_string()))
    }
    fn error(self, error: impl Into<AppError>) {
        let error = error.into();
        eprintln!("{error}");
        let e = error.localized();
        let explanation = error.explanation();
        self.status.set(res::str::error_status(e.clone()).format());
        self.busy.set(false);
        if self.reader_open.get_untracked().is_none() {
            day::task(async move {
                alert(res::str::error())
                    .message(explanation)
                    .button(res::str::done(), ())
                    .present()
                    .await;
            });
        }
    }
    fn eval(self, code: String) {
        let Some(scope) = self
            .reader_scope
            .try_get()
            .flatten()
            .filter(|s| s.is_alive())
        else {
            return;
        };
        let task = day::task(async move {
            if let Err(error) = self.js.eval(code).await
                && scope.is_alive()
                && self.reader_scope.try_get() == Some(Some(scope))
            {
                self.error(AppError::reader(error));
            }
        });
        // A reader command belongs to this web view, including when settings replace it.
        // Closing it cancels pending work instead of reporting an expected ViewGone error.
        scope.on_cleanup(move || task.abort());
    }
    fn open(self, b: epub::Book) {
        if let Some(db) = self.database.get_untracked()
            && let Err(e) = db.opened(&b.id, now_ms() as i64)
        {
            self.error(e.to_string());
            return;
        }
        self.book.set(None);
        self.ready.set(false);
        self.toc.set(0);
        self.position.set(String::new());
        self.book.set(Some(Arc::new(b)));
        self.reader_settings.set(false);
        self.reader_open.set(Some(ReaderRoute::Reading));
        self.busy.set(false);
        self.status.set(String::new());
    }
    fn load(self, id: String, manual: bool) {
        #[cfg(target_arch = "wasm32")]
        let _ = manual;
        self.busy.set(true);
        day::task(async move {
            #[cfg(not(target_arch = "wasm32"))]
            sync::before_open(manual).await;
            #[cfg(not(target_arch = "wasm32"))]
            if let Err(error) = sync::ensure_book(&id, manual).await {
                self.error(AppError::detail(res::str::dav_failed, error));
                return;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Err(error) = sync::choose_position(&id).await {
                self.error(AppError::detail(res::str::dav_failed, error));
                return;
            }
            match epub::open_saved(&id).await {
                Ok(book) => self.open(book),
                Err(error) => self.error(error),
            }
        });
    }
    fn on_link(self, u: &str) -> LinkPolicy {
        let Ok(u) = url::Url::parse(u) else {
            return LinkPolicy::Ignore;
        };
        if u.scheme() != "stanza" {
            return LinkPolicy::Ignore;
        }
        let data = u
            .query_pairs()
            .find(|(k, _)| k == "data")
            .and_then(|(_, v)| serde_json::from_str::<serde_json::Value>(&v).ok())
            .unwrap_or_default();
        match u.host_str() {
            Some("ready") => {
                if !self.ready.get_untracked()
                    && let Some(b) = self.book.get_untracked()
                {
                    let mut prefs = reader_config();
                    prefs["speech"] = read_aloud::capability().into();
                    let pos = self
                        .database
                        .get_untracked()
                        .and_then(|db| db.book(&b.id))
                        .map(|b| {
                            serde_json::json!({"chapter":b.chapter,"progress":b.progress})
                                .to_string()
                        })
                        .unwrap_or_else(|| "{}".into());
                    let json = serde_json::to_string(&*b)
                        .expect("a book manifest is strings, flags and lists, which serialize");
                    self.ready.set(true);
                    let labels = serde_json::json!({
                        "close":res::str::back_library().format(), "contents":res::str::contents().format(),
                        "appearance":res::str::settings().format(), "previous":res::str::previous().format(),
                        "next":res::str::next().format(), "chapter":res::str::chapter().format(),
                        "done":res::str::done().format(), "hint":res::str::reader_gestures().format(),
                        "appTitle":res::str::app_title().format(), "appearanceGlyph":res::str::appearance_glyph().format(),
                        "position":res::str::position_text(res::str::PositionText {
                            chapter: "{chapter}", chapters: "{chapters}", page: "{page}", pages: "{pages}",
                        }).format(),
                        "bookmarkAdd":res::str::bookmark_add().format(),
                        "bookmarkRemove":res::str::bookmark_remove().format(),
                        "bookmarks":res::str::bookmarks().format(),
                        "bookmarksEmpty":res::str::bookmarks_empty().format(),
                        "chapterPosition":res::str::chapter_position().format(),
                        "returnPosition":res::str::return_position().format(),
                        "contentsSearch":res::str::contents_search().format(),
                        "contentsEmpty":res::str::contents_empty().format(),
                        "lineGuide":res::str::line_guide().format(),
                        "readAloud":res::str::read_aloud().format(), "pauseSpeech":res::str::pause_reading().format(),
                        "resumeSpeech":res::str::resume_reading().format(),
                        "bookPercent":res::str::book_percent("{percent}").format(),
                        "estimating":res::str::estimating_time().format(),
                        "minutesLeft":res::str::minutes_left("{minutes}").format(),
                        "hoursLeft":res::str::hours_left(res::str::HoursLeft { hours:"{hours}", minutes:"{minutes}" }).format(),
                        "chapterPercent":res::str::chapter_percent("{percent}").format(),
                        "locale":day::locale().get_untracked(),
                    });
                    let bookmarks = self
                        .database
                        .get_untracked()
                        .map(|db| db.bookmark_query(&b.id).try_collect())
                        .transpose();
                    match bookmarks {
                        Ok(rows) => self.eval(format!(
                            "stanza.load({json},{prefs},{pos},{labels},{})",
                            serde_json::to_string(&rows.unwrap_or_default())
                                .expect("bookmark rows are plain fields, which serialize")
                        )),
                        Err(error) => self.error(error.to_string()),
                    }
                }
            }
            Some("bookmark") => {
                if let (Some(book), Some(db)) =
                    (self.book.get_untracked(), self.database.get_untracked())
                {
                    let result = if let Some(id) = data["remove"].as_str() {
                        db.remove_bookmark(&book.id, id)
                    } else if let (Some(chapter), Some(progress)) =
                        (data["chapter"].as_u64(), data["progress"].as_f64())
                    {
                        if let Some(entry) = book.chapters.get(chapter as usize) {
                            db.add_bookmark(&book.id, chapter as u32, progress, entry.title.clone())
                        } else {
                            return LinkPolicy::Ignore;
                        }
                    } else {
                        return LinkPolicy::Ignore;
                    };
                    if let Err(error) = result {
                        self.error(error.to_string());
                    }
                }
            }
            Some("position") => {
                if let Some(b) = self.book.get_untracked() {
                    if let Some(db) = self.database.get_untracked()
                        && let Err(e) = db.position(
                            &b.id,
                            data["chapter"].as_u64().unwrap_or(0) as u32,
                            data["progress"].as_f64().unwrap_or(0.),
                        )
                    {
                        self.error(e.to_string())
                    }
                    let c = data["chapter"].as_u64().unwrap_or(0) + 1;
                    let p = data["page"].as_u64().unwrap_or(0) + 1;
                    let n = data["pages"].as_u64().unwrap_or(1);
                    self.position.set(
                        res::str::position_text(res::str::PositionText {
                            chapter: c as i64,
                            chapters: b.chapters.len() as i64,
                            page: p as i64,
                            pages: n as i64,
                        })
                        .format(),
                    );
                }
            }
            Some("close") => {
                self.reader_scope.set(None);
                self.ready.set(false);
                #[cfg(not(target_arch = "wasm32"))]
                sync::flush();
                if self.document_window {
                    if let Some(book) = self.book.get_untracked()
                        && let Some(window) = day::window_by_key(&format!("reader-{}", book.id))
                    {
                        window.close();
                    }
                    return LinkPolicy::Ignore;
                }
                self.reader_open.set(None);
                self.section.set(AppSection::Library);
            }
            Some("speech-error") => self.error(AppError::new(res::str::speech_failed)),
            Some("speech") => read_aloud::speak(self, &data),
            Some("speech-stop") => {
                if let (Some(scope), Some(id)) =
                    (self.reader_scope.get_untracked(), data["id"].as_u64())
                {
                    read_aloud::stop(scope, Some(id));
                }
            }
            Some("settings") => self.reader_settings.set(true),
            Some("error") => self.error(AppError::detail(res::str::epub_chapter_missing, data)),
            Some("link") => {
                if let Some(link) = data["url"].as_str()
                    && (link.starts_with("https://") || link.starts_with("http://"))
                {
                    open_link(link)
                }
            }
            _ => {}
        }
        LinkPolicy::Ignore
    }
}
fn http_client() -> day_part_http::Client {
    day_part_http::Client::builder()
        .user_agent(USER_AGENT)
        .timeout_total(std::time::Duration::from_secs(90))
        .build()
}
async fn fetch_bytes(url: &str, limit: usize) -> Result<(Vec<u8>, String), AppError> {
    let response = http_get(
        &http_client(),
        url,
        "application/atom+xml, application/opds+json, */*",
    )
    .await?;
    let final_url = response.url().to_owned();
    Ok((read_body(response, limit, |_, _| Ok(())).await?, final_url))
}
async fn http_get(
    client: &day_part_http::Client,
    url: &str,
    accept: &str,
) -> Result<day_part_http::Streaming, AppError> {
    let url = opds::resolve(url, "")?;
    let r = client
        .send_future(day_part_http::Request::get(url).header("Accept", accept))
        .await
        .map_err(|e| AppError::detail(res::str::network_failed, e))?;
    if !(200..300).contains(&r.status()) {
        return Err(AppError::detail(
            res::str::network_failed,
            format!("HTTP {} · {}", r.status(), r.url()),
        ));
    }
    Ok(r)
}
async fn read_body(
    r: day_part_http::Streaming,
    limit: usize,
    mut received: impl FnMut(&[u8], Option<u64>) -> Result<(), AppError>,
) -> Result<Vec<u8>, AppError> {
    if r.expected_length().is_some_and(|n| n > limit as u64) {
        return Err(AppError::new(res::str::download_limit));
    }
    let total = r.expected_length();
    let mut body = r.into_body();
    let mut bytes = Vec::new();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.map_err(|e| AppError::detail(res::str::network_failed, e))?;
        if bytes.len() + chunk.len() > limit {
            return Err(AppError::new(res::str::download_limit));
        }
        bytes.extend(chunk);
        received(&bytes, total)?;
    }
    Ok(bytes)
}
// Android recreates the activity on an appearance or language change, then restores the
// reading route on the new tree. The manifest for that route must outlive the old tree.
#[cfg(target_os = "android")]
thread_local! {
    static PRIMARY_BOOK: Signal<Option<Arc<epub::Book>>> = Signal::global(None);
}

pub fn root() -> impl Piece {
    catalog_config::initialize();
    let prefs = install_preferences();
    let database = storage::Library::open().and_then(|db| {
        db.import_preferences()?;
        Ok(db)
    });
    let database_error = database
        .as_ref()
        .err()
        .map(|e| {
            day::error!("Cannot open library database: {e}");
            res::str::database_unavailable().format()
        })
        .unwrap_or_default();
    let database = database.ok();
    let a = App {
        document_window: false,
        catalog_books: database.as_ref().map(storage::Library::catalog_books),
        database: Signal::new(database),
        section: Signal::new(AppSection::Library),
        reader_open: Signal::new(None),
        reader_settings: Signal::new(false),
        library_query: Signal::new(String::new()),
        url: Signal::new(String::new()),
        catalog_path: Signal::new(Vec::new()),
        catalog_forward: Signal::new(Vec::new()),
        catalog_serial: Signal::new(0),
        catalog_focus: Signal::new(false),
        catalog_editor: Signal::new(None),
        library_path: Signal::new(Vec::new()),
        library_selection: Signal::new(None),
        #[cfg(target_os = "android")]
        book: PRIMARY_BOOK.with(|book| *book),
        #[cfg(not(target_os = "android"))]
        book: Signal::new(None),
        status: Signal::new(database_error),
        busy: Signal::new(false),
        download: Signal::new(None),
        download_task: Signal::new(None),
        js: JsHandle::new(),
        reader_scope: Signal::new(None),
        ready: Signal::new(false),
        position: Signal::new(String::new()),
        toc: Signal::new(0),
    };
    if let Some(db) = a.database.get_untracked() {
        let errors = db.error();
        watch(
            move || errors.get(),
            move |error, _| {
                if let Some(error) = error {
                    a.error(AppError::detail(res::str::database_unavailable, error));
                }
            },
        );
        // Check when returning to library/catalog navigation; readers in this process
        // already share the container, while other processes can write the same library.
        watch(
            move || (a.section.get(), a.reader_open.get().is_some()),
            move |_, _| {
                if let Err(error) = db.check_external() {
                    a.error(error.to_string());
                }
            },
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    watch(
        move || a.reader_open.get().is_some(),
        move |open, previous| {
            if !*open && previous == Some(&true) {
                #[cfg(target_os = "android")]
                a.book.set(None);
                sync::flush();
            }
        },
    );
    watch(content_restrictions::revision, move |_, _| {
        a.catalog_path.update(|path| {
            if let Some(index) = path.iter().position(|page| {
                page.publication
                    .as_ref()
                    .is_some_and(content_restrictions::publication_hidden)
            }) {
                path.truncate(index);
            }
        });
    });
    documents::register(a);
    catalog_config::start(a);
    browser::observe_path(a);
    if let Some(db) = a.database.get_untracked() {
        day::task(async move {
            let errors = legacy::migrate(db.clone()).await;
            if let Err(error) = seed_library(&db).await {
                a.error(error);
            }

            // Enrich older Day libraries in the background. Authors are parsed as separate
            // creators; a comma in a person's name is never treated as a delimiter. The
            // current index version already carries the current parser's metadata, so a book
            // that names no author is not parsed and indexed again on every launch.
            let books = match db.try_books() {
                Ok(books) => books,
                Err(e) => {
                    a.error(e.to_string());
                    return;
                }
            };
            #[cfg(not(target_arch = "wasm32"))]
            {
                // Rename local EPUBs independently of WebDAV and index versions. Finish
                // before sync/reopening can adopt another filename for the same edition.
                let names = books
                    .iter()
                    .map(|book| (book.id.clone(), book.title.clone()))
                    .collect::<Vec<_>>();
                let migration = covers::background(move || {
                    shelf::root()
                        .map(|root| shelf::migrate_legacy_names(&root, &names))
                        .map_err(|error| error.to_string())
                })
                .await;
                match migration {
                    Ok(Ok((_, failures))) if failures.is_empty() => {}
                    Ok(Ok((_, failures))) => a.error(AppError::detail(
                        res::str::operation_failed,
                        failures.join("\n"),
                    )),
                    Ok(Err(error)) | Err(error) => {
                        a.error(AppError::detail(res::str::operation_failed, error))
                    }
                }
                sync::start(a);
            }
            reopen_last_book(a);
            for book in books {
                if db
                    .book(&book.id)
                    .is_some_and(|b| b.indexed == storage::SEARCH_INDEX_VERSION)
                {
                    continue;
                }
                if let Ok(mut parsed) = epub::open_saved(&book.id).await {
                    if let Some(old) = db.metadata(&book.id) {
                        parsed.metadata.supplement(&old);
                    }
                    if let Err(e) = storage::index_book(&db, &parsed).await {
                        a.error(e);
                    }
                }
            }

            if !errors.is_empty() {
                a.error(AppError::detail(
                    res::str::legacy_import_failed,
                    errors.join("\n"),
                ))
            }
        });
    }
    // A change is pushed to the book live, from a settings sheet over it or a menu command.
    watch(reader_config, move |p, _| {
        if a.ready.get_untracked() && a.reader_open.get_untracked().is_some() {
            a.eval(format!("stanza.configure({p})"))
        }
    });
    let open_book = documents::open_command(a);
    app_menu(move || {
        vec![
            sub_menu(
                res::str::file_menu(),
                vec![
                    open_book.menu_item(),
                    menu_separator(),
                    menu_role(MenuRole::CloseWindow),
                ],
            )
            .bar_role(MenuBarRole::File),
            sub_menu(
                res::str::catalogs(),
                vec![
                    menu_item(res::str::add_catalog())
                        .id(id!(add_opds_catalog))
                        .icon(crate::res::vectors::plus.symbol())
                        .enabled(a.reader_open.get().is_none() && a.catalog_editor.get().is_none())
                        .action(move || {
                            a.catalog_editor.set(Some(catalog_editor::EditorRoute::Add))
                        }),
                    menu_item(res::str::manage_catalogs())
                        .id(id!(manage_catalogs_menu))
                        .icon(crate::res::vectors::gearshape.symbol())
                        .enabled(a.reader_open.get().is_none() && a.catalog_editor.get().is_none())
                        .action(move || {
                            a.section.set(AppSection::Catalogs);
                            a.manage_catalogs()
                        }),
                ],
            ),
            sub_menu(
                res::str::view_menu(),
                vec![
                    menu_item(res::str::increase_font())
                        .id(id!(increase_font))
                        .key("+")
                        .enabled(FONT_SIZE.get() < 40.)
                        .action(|| FONT_SIZE.set((FONT_SIZE.get_untracked() + 1.).min(40.))),
                    menu_item(res::str::decrease_font())
                        .id(id!(decrease_font))
                        .key("-")
                        .enabled(FONT_SIZE.get() > 12.)
                        .action(|| FONT_SIZE.set((FONT_SIZE.get_untracked() - 1.).max(12.))),
                    menu_separator(),
                    menu_role(MenuRole::Fullscreen),
                ],
            )
            .bar_role(MenuBarRole::View),
        ]
    });
    let style = if cfg!(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos"
    )) {
        NavStyle::Tabs
    } else if cfg!(target_arch = "wasm32") {
        NavStyle::Automatic
    } else {
        NavStyle::Sidebar
    };
    let navigation = nav(a.section)
        .title(res::str::app_title())
        .style(style)
        .items((
            item(AppSection::Library, res::str::library())
                .icon(res::vectors::tab_library)
                .page(move || {
                    #[cfg(feature = "appkit")]
                    {
                        library::desktop_detail(a)
                    }
                    #[cfg(not(feature = "appkit"))]
                    {
                        library::view(a)
                    }
                }),
            item(AppSection::Catalogs, res::str::catalogs())
                .icon(res::vectors::tab_catalogs)
                .page(move || browser::view(a)),
            // Settings is a section on every platform; on the desktops the Settings… window is a
            // second way to the same pages.
            item(AppSection::Settings, res::str::settings())
                .icon(res::vectors::tab_settings)
                .page(move || prefs.page()),
        ));
    #[cfg(feature = "appkit")]
    let navigation = navigation.content_list(
        ContentList::new(move || library::view(a))
            .width(340.)
            .only_for(|key: &AppSection| *key == AppSection::Library),
    );
    zstack((
        navigation.id(id!(navigation)),
        cover(a.reader_open, move |_: &ReaderRoute| reader(a)),
        // A modal sheet over the catalogs it edits: a form sheet on an iPad, a window sheet on
        // the Mac, a card over the dimmed window on the other wide screens, and a full-window
        // sheet on a phone.
        cover(
            a.catalog_editor,
            move |route: &catalog_editor::EditorRoute| catalog_editor::view(a, route.clone()),
        )
        .sheet()
        .unrouted(),
    ))
}
/// Reopen, at launch, the book that was open when the app last left the foreground (phones and
/// tablets). There the system ends a backgrounded app without asking, so leaving a book open
/// and coming back later should find it still open, at the page the reader saved.
///
/// Only a clean exit counts. The book is written down on leaving the foreground and forgotten
/// on returning to it, so a crash while reading, which never left the foreground, never brings
/// the reader back into the book that crashed it. Closing the book first leaves nothing to write.
fn reopen_last_book(a: App) {
    if !cfg!(any(
        feature = "uikit",
        feature = "material",
        feature = "arkui"
    )) {
        return;
    }
    let id = REOPEN_BOOK.get_untracked();
    REOPEN_BOOK.reset();
    if !id.is_empty()
        && a.database
            .get_untracked()
            .is_some_and(|db| db.book(&id).is_some())
    {
        a.load(id, false);
    }
    on_lifecycle(Lifecycle::DidEnterBackground, move || {
        if a.reader_open.get_untracked().is_some()
            && let Some(book) = a.book.get_untracked()
        {
            REOPEN_BOOK.set(book.id.clone());
        }
    });
    on_lifecycle(Lifecycle::WillEnterForeground, || REOPEN_BOOK.reset());
}

/// Remote and downloaded books share the same presentation. The caller supplies
/// the available metadata, cover source and primary action.
fn book_overview(
    title: String,
    author: String,
    title_id: ElementId,
    cover: impl Piece,
    metadata: Signal<Option<metadata::Metadata>>,
    action: impl Piece,
) -> impl Piece {
    column((
        cover,
        label(title)
            .font(Font::Title)
            .bold()
            .a11y(|x| x.role(Role::Heading(1)))
            .id(title_id),
        label(author).secondary(),
        label(move || metadata.get().map(|m| m.subtitle).unwrap_or_default())
            .font(Font::Footnote)
            .secondary(),
        action,
        when(move || metadata.get().is_none(), spinner),
        when(
            move || metadata.get().is_some(),
            move || metadata::panel(metadata.get_untracked().unwrap_or_default()),
        ),
    ))
    .spacing(Space::L)
    .padding(Space::XL)
}
fn details(a: App, publication: opds::Publication) -> impl Piece {
    // Feeds often list summaries; the complete entry adds the description, subjects and links.
    let shown = Signal::new(
        publication
            .detail
            .is_empty()
            .then(|| publication.summary_metadata()),
    );
    let current = Signal::new(publication.clone());
    let epub = Signal::new(publication.epub().cloned());
    let checking = Signal::new(false);
    let task = day::task(async move {
        let detail = current.get_untracked().detail;
        if !detail.is_empty() {
            if let Ok(feed) = browser::load_feed(detail).await
                && let Some(full) = feed.entries.into_iter().next()
            {
                current.update(|p| p.supplement(full));
            }
            shown.set(Some(
                current.with_untracked(opds::Publication::summary_metadata),
            ));
        }
        let p = current.get_untracked();
        if let Some(link) = p.epub() {
            if let Some(n) = link.length {
                shown.update(|m| {
                    if let Some(m) = m {
                        m.bytes = m.bytes.or(Some(n));
                    }
                });
            }
            epub.set(Some(link.clone()));
        } else if let Some(item) = p.archive_item() {
            checking.set(true);
            if let Ok((files, _)) = fetch_bytes(&opds::archive_files_url(&item), 1 << 20).await {
                epub.set(opds::archive_epub(&item, &files));
            }
            checking.set(false);
        }
    });
    Scope::current().on_cleanup(move || task.abort());
    let owned = Memo::new(move || a.local_edition(&current.get(), epub.get().as_ref()));
    when(
        move || !content_restrictions::publication_hidden(&current.get()),
        move || {
            book_overview(
                publication.title.clone(),
                publication.author.clone(),
                id!(publication_title),
                covers::view(
                    move || content_restrictions::publication_cover(&current.get()),
                    160.,
                    220.,
                ),
                shown,
                column((
                    acquisition::controls(a, current, epub, shown, owned),
                    // Only while there is no download to offer: still checking, or why there is none.
                    when(
                        move || owned.get().is_none() && epub.get().is_none(),
                        move || {
                            label(move || {
                                if checking.get() || shown.get().is_none() {
                                    res::str::epub_checking().format()
                                } else {
                                    match current.get().unavailable() {
                                        opds::Unavailable::Account => {
                                            res::str::unavailable_account()
                                        }
                                        opds::Unavailable::Pdf => res::str::unavailable_pdf(),
                                        opds::Unavailable::Audio => res::str::unavailable_audio(),
                                        opds::Unavailable::Other => res::str::unavailable_other(),
                                    }
                                    .format()
                                }
                            })
                            .font(Font::Footnote)
                            .secondary()
                            .id(id!(publication_availability))
                        },
                    ),
                    when(
                        move || {
                            owned.get().is_none()
                                && epub.get().is_none()
                                && !checking.get()
                                && shown.get().is_some()
                                && !current.get().web.is_empty()
                        },
                        move || {
                            button(res::str::view_on_web())
                                .bordered()
                                .action(move || open_link(&current.get_untracked().web))
                                .id(id!(publication_web))
                        },
                    ),
                    column((each(
                        items(
                            move || browse_rows(current.get().browse),
                            |(i, l): &(usize, opds::Link)| format!("{i}:{}:{}", l.rel, l.url),
                        ),
                        move |link| {
                            let title = move || {
                                let l = link.get().1;
                                if l.rel == "author" {
                                    res::str::more_by(l.title).format()
                                } else {
                                    l.title
                                }
                            };
                            // A heading row opens nothing: it names the group below it. Its key, which
                            // ends in its (empty) address, says so for the row's life.
                            if link.key().ends_with(':') {
                                return label(move || link.get().1.title)
                                    .font(Font::Headline)
                                    .a11y(|x| x.role(Role::Heading(2)))
                                    .padding(Insets {
                                        top: 14.,
                                        bottom: 4.,
                                        ..Insets::default()
                                    })
                                    .id_of(move || {
                                        id!(publication_browse_heading, link.get().1.rel)
                                    })
                                    .any();
                            }
                            row((
                                label(title).grow(Dimension::Both),
                                vector(res::vectors::chevron_forward)
                                    .frame(12., 24.)
                                    .decorative(),
                            ))
                            .spacing(Space::M)
                            .padding(Insets::symmetric(0., 10.))
                            .on_tap(move || {
                                let l = link.get().1;
                                a.browse_named(l.url, false, title())
                            })
                            .a11y(move |x| x.role(Role::Button).label(title))
                            .id_of(move || id!(publication_browse, link.get().0))
                            .any()
                        },
                    ),))
                    .align(HAlign::Leading),
                ))
                .spacing(Space::S),
            )
        },
    )
    .otherwise(|| {
        label(res::str::catalog_no_results())
            .secondary()
            .padding(Space::XL)
    })
}
/// A size in bytes as the reader's language writes megabytes.
fn megabytes(bytes: u64) -> String {
    res::str::file_size_mb(day::format_decimal(bytes as f64 / 1_048_576., 1)).format()
}

/// A book's browse links in groups: its people first, then its shelves and subjects under their
/// own headings, then related lists. A heading is a link with no address, numbered with the rows
/// so every row's index stays the one the link had in `browse`.
fn browse_rows(browse: Vec<opds::Link>) -> Vec<(usize, opds::Link)> {
    let indexed: Vec<(usize, opds::Link)> = browse.into_iter().enumerate().collect();
    let of = |rel: &str| {
        indexed
            .iter()
            .filter(|(_, l)| l.rel == rel)
            .cloned()
            .collect::<Vec<_>>()
    };
    let heading = |rel: &str, title: String| opds::Link {
        title,
        rel: rel.into(),
        ..Default::default()
    };
    let mut rows = of("author");
    for (rel, title) in [
        ("shelf", res::str::bookshelves().format()),
        ("subject", res::str::subjects().format()),
    ] {
        let group = of(rel);
        if !group.is_empty() {
            rows.push((usize::MAX - rows.len(), heading(rel, title)));
            rows.extend(group);
        }
    }
    rows.extend(
        indexed
            .iter()
            .filter(|(_, l)| !["author", "shelf", "subject"].contains(&l.rel.as_str()))
            .cloned(),
    );
    rows
}

fn local_details(a: App, book: Saved) -> impl Piece {
    let initial = a
        .database
        .get_untracked()
        .and_then(|db| db.metadata(&book.id));
    let metadata = Signal::new(initial);
    let id = book.id.clone();
    if metadata.get_untracked().is_none() {
        let task = day::task(async move {
            // Enrich old entries without changing their reading position or last-opened date.
            if let Ok(parsed) = epub::open_saved(&id).await {
                if let Some(db) = a.database.get_untracked()
                    && let Err(e) = db.save_metadata(&id, &parsed.metadata)
                {
                    a.error(e.to_string());
                }
                metadata.set(Some(parsed.metadata));
                return;
            }
            metadata.set(Some(metadata::Metadata::default()));
        });
        Scope::current().on_cleanup(move || task.abort());
    }
    let source = book
        .cover
        .map(|p| format!("library:{p}"))
        .unwrap_or_default();
    let id = book.id;
    book_overview(
        book.title,
        book.author,
        id!(local_book_title),
        covers::view(move || source.clone(), 160., 220.),
        metadata,
        button(res::str::open_book())
            .prominent()
            .enabled(move || !a.busy.get())
            .action(move || a.load(id.clone(), true))
            .id(id!(open_local_book))
            .height(50.)
            .grow(Dimension::Width),
    )
}
/// Whether the window is compact (phone width), where the reader's settings open as a half
/// sheet; a wider one shows them as a modal sheet over the book.
fn compact_window() -> bool {
    day::size_class().is_some_and(|c| c.width == WidthClass::Compact)
}

/// One of the reader's settings sheets, open while the settings are and the window matches
/// `half` (compact for the half sheet, wider for the modal one). Either way the book stays in
/// view underneath, and each change reaches it as it is made. A desktop reader window has
/// neither: its settings take the reader's place (the platform sheet belongs to the main window).
/// Pulling a sheet down, or Back, closes the settings.
#[derive(Clone, Copy)]
struct SettingsSheet {
    app: App,
    half: bool,
}

impl SettingsSheet {
    fn shown(self, open: bool, compact: bool) -> Option<String> {
        (open && !self.app.document_window && compact == self.half).then(|| "settings".into())
    }
}

impl Binding<Option<String>> for SettingsSheet {
    fn read(&self) -> Option<String> {
        self.shown(self.app.reader_settings.get(), compact_window())
    }
    fn peek(&self) -> Option<String> {
        self.shown(
            self.app.reader_settings.get_untracked(),
            untrack(compact_window),
        )
    }
    fn write(&self, v: Option<String>) {
        self.app.reader_settings.set(v.is_some());
    }
}

/// The reader's settings under their title and Done button, padded by `edges` (a top and a
/// bottom inset). Only the title row takes side padding: each platform's groups bring their own
/// margins.
fn reader_settings_panel<M>(a: App, edges: impl IntoReactive<Insets, M>) -> impl Piece {
    column((
        row((
            label(res::str::settings())
                .font(Font::Title)
                .a11y(|x| x.role(Role::Heading(1))),
            spacer(),
            button(res::str::done())
                .action(move || a.reader_settings.set(false))
                .id(id!(reader_settings_done)),
        ))
        .padding(Insets::symmetric(20., 0.)),
        reader_settings_sheet(),
    ))
    .spacing(Space::L)
    .padding(edges)
}

fn reader(a: App) -> impl Piece {
    zstack((
        // A desktop reader window's settings take the reader's place, and closing them reloads
        // the book; under either sheet the web view stays, and changes reach it live.
        when(
            move || a.reader_settings.get() && a.document_window,
            move || {
                reader_settings_panel(a, || Insets {
                    top: day::safe_area().top + 16.,
                    bottom: day::safe_area().bottom + 16.,
                    ..Insets::default()
                })
            },
        )
        .otherwise(move || {
            a.ready.set(false);
            reader_resources::view(a).js(a.js).id(id!(book_webview))
        }),
        cover(SettingsSheet { app: a, half: true }, move |_: &String| {
            reader_settings_panel(a, || Insets {
                top: 20.,
                bottom: day::safe_area().bottom,
                ..Insets::default()
            })
        })
        .half_sheet()
        .dismiss_on_outside_tap()
        .unrouted(),
        cover(
            SettingsSheet {
                app: a,
                half: false,
            },
            move |_: &String| {
                reader_settings_panel(
                    a,
                    Insets {
                        top: 20.,
                        bottom: 20.,
                        ..Insets::default()
                    },
                )
            },
        )
        .sheet()
        .dismiss_on_outside_tap()
        .unrouted(),
    ))
    .status_bar_hidden(|| HIDE_STATUS_BAR.get())
}

fn now_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        day_toolkit_dom::now_epoch_ms()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_books_without_covers_deserialize() {
        let book: Saved =
            serde_json::from_str(r#"{"id":"sample","title":"A","author":"B"}"#).unwrap();
        assert!(book.cover.is_none());
    }

    #[test]
    fn reader_colors_pack_as_the_bridge_reads_them() {
        assert_eq!(rgb_u32(DEFAULT_PAPER, DEFAULT_INK), 0xf4ead6);
        assert_eq!(rgb_u32("not a color", DEFAULT_INK), 0x30343b);
        assert_eq!(rgb_u32("", ""), 0);
    }

    #[test]
    fn every_bundled_locale_is_offered() {
        let tags: Vec<&str> = res::locales::ALL.iter().map(|(tag, _)| *tag).collect();
        assert_eq!(tags.len(), 13);
        for tag in ["en", "ar", "pt-BR", "zh-CN"] {
            assert!(tags.contains(&tag), "{tag} missing from res::locales::ALL");
        }
    }
}
