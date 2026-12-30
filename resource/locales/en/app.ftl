# SPDX-License-Identifier: CC-BY-SA-4.0

app_title = Stanza Redux
language_name = English
library = Library
catalogs = Catalogs
reader = Read
settings = Settings
error = Unable to complete:
loading = Loading…
downloading = Downloading…
in_library = In library
importing_book = Importing book…
chapter = Chapter
cancel = Cancel
library_title = Your next chapter
library_hint = Downloaded books stay on this device, ready to read offline.
delete = Remove
catalog_url = OPDS catalog URL
go = Open
save = Save catalog
back = Back
search = Search
details = Book details
next_results = Next results
download = Download Book (EPUB)
previous = Previous
next = Next
reader_empty = Choose a book from your library or download one from a catalog.
font_size = Text size
margins = Side margins
vertical_margin = Vertical margin
line_height = Line spacing
theme = Theme
light = Light
sepia = Sepia
dark = Dark
font = Typeface
reading_mode = Mode
reading_mode_hint = Auto fits one or two columns to the screen. Scrolling shows chapters in one continuous column.
import = Import EPUB
too_large = This book exceeds the 64 MB limit.
serif = Serif
sans = Sans serif
mono = Monospace
font_montserrat = Montserrat
font_noto_sans = Noto Sans
font_noto_serif = Noto Serif
custom = Custom
paper_color = Custom paper color
ink_color = Custom text color
back_library = Library
contents = Contents
done = Done
reader_gestures = Tap the edges or swipe to turn pages. Tap the middle for controls.
view_menu = View
manage = Manage
search_library = Search your library
recent = Recently added
title_sort = Title
author_sort = Author
language = Language

database_unavailable = Database unavailable. Restart the app or check available storage.

forward = Forward
browse = Browse
manage_catalogs = Manage catalogs
catalog_name = Catalog name
add_catalog = Add OPDS catalog
catalog_exists = This catalog is already in your list.
remove_catalog = Remove catalog
catalog_manager_touch_hint = Touch and hold a catalog to move it. Tap it to edit or remove it.
catalog_manager_desktop_hint = Drag catalogs to reorder them. Double-click one to edit it.
choose_publication = Select a book to see its details.

genre = Genre
publisher = Publisher
published = Published
series = Series
contributors = Contributors
bookshelves = Bookshelves
subjects = Subjects
role_translator = Translator
role_editor = Editor
role_illustrator = Illustrator
role_artist = Artist
role_narrator = Narrator
download_size = Download Book (EPUB { $size })
identifier = Identifier
rights = Rights
updated = Updated
format = Format
pages = Pages
chapters = Chapters
file_size = File size
about_book = About this book
book_information = Book information
open_book = Open Book
line_guide = Reading line guide
scrolling_guide_hint = Scroll the text beneath the guide. When you stop, the nearest line settles at the center of the screen.
line_guide_hint = Drag the band to move it, or point to a line with the mouse. Start outside the band to select text or turn a page.
book_percent = { $percent } of book
estimating_time = Estimating reading time…
minutes_left = About { $minutes } min left
hours_left = About { $hours } h { $minutes } min left
justified = Justified text
hyphenation = Hyphenation
hide_status_bar = Hide status bar
left_tap_advances = Left tap advances
paragraph_spacing = Paragraph spacing
typography = Typography
page_layout = Page layout
settings_reading = Reading
settings_reader_theme = Reader theme
settings_controls = Controls

# App-owned text, including reader chrome and error messages.
error_status = Unable to complete: { $message }
operation_failed = The operation could not be completed. Please try again.
network_failed = Unable to connect. Check your connection and try again.
http_failed = The server returned HTTP { $status }.
download_limit = The download exceeds the allowed size.
cancel_download_progress = Cancel · { $progress }
download_web_page = The download link opened a web page. A direct EPUB download is required.
file_size_mb = { $size } MB
format_epub = EPUB
font_theme_default = Theme default
font_literata = Literata
font_atkinson = Atkinson Hyperlegible Next
theme_paper = Paper
theme_quiet = Quiet Gray
theme_sage = Sage
theme_solarized_light = Solarized Light
theme_solarized_dark = Solarized Dark
theme_gruvbox_light = Gruvbox Light
theme_gruvbox_dark = Gruvbox Dark
theme_nord = Nord
theme_default = Default
column_auto = Auto
column_one = Single-Column
column_two = Double-Column
mode_scrolling = Scrolling
language_english = English
language_french = Français
position_text = Chapter { $chapter }/{ $chapters } · { $page }/{ $pages }
appearance_glyph = Aa
epub_invalid = This file is not a valid EPUB book.
epub_resources_limit = This EPUB contains too many resources.
epub_unsafe_path = This EPUB contains an unsafe resource path.
epub_size_limit = This EPUB exceeds the resource size limit.
epub_resource_missing = A resource required by this EPUB is missing.
epub_package_missing = The EPUB package document is missing.
epub_chapter_missing = A chapter required by this EPUB is missing.
epub_no_chapters = This EPUB has no readable chapters.
epub_encryption_invalid = This EPUB contains invalid encryption information.
epub_font_invalid = An embedded font in this EPUB is invalid or missing.
epub_drm = DRM-encrypted EPUB books are not supported.
catalog_http_only = Catalog links must use HTTP or HTTPS.
catalog_invalid = This document is not a valid OPDS catalog.
search_invalid = This catalog’s search format is not supported.
search_missing = This catalog does not provide a search template.
legacy_import_failed = Some books from the previous version could not be imported.
sample_unavailable = The bundled sample book could not be opened.

library_recents = Recents
library_titles = Titles
library_authors = Authors
library_genres = Genres
library_recents_summary = { $n ->
    [0] No books opened yet
    [one] { $n } recently opened book
   *[other] { $n } recently opened books
}
library_titles_summary = { $n ->
    [0] No books yet
    [one] { $n } book
   *[other] { $n } books
}
library_authors_summary = { $n ->
    [0] No authors yet
    [one] { $n } author
   *[other] { $n } authors
}
library_genres_summary = { $n ->
    [0] No genres yet
    [one] { $n } genre
   *[other] { $n } genres
}
unknown_author = Unknown author
unknown_genre = Unclassified
library_no_results = No books here yet.
library_recents_hint = Your 50 most recently opened books appear here.
library_select_book = Select a book to see its details.
remove_book_question = Remove this book from your library?

edit_catalog = Edit catalog
validate_catalog = Validate
catalog_validation = Catalog information
catalog_validating = Checking catalog…
catalog_validated = Catalog verified
catalog_counts = { $books } books · { $links } browsing links
catalog_title = Published title
catalog_updated = Updated
catalog_description = Description
catalog_title_hint = Choose the name shown in your catalog list.

file_menu = File
open_book_file = Open Book…
increase_font = Increase Font Size
decrease_font = Decrease Font Size
book_import_failed = Could not import the book.

bookmark_add = Bookmark this page
bookmark_remove = Remove bookmark
bookmarks = Bookmarks
bookmarks_empty = No bookmarks yet. Use the bookmark button to save a page.
chapter_position = Position in chapter
return_position = Return to previous position
contents_search = Find a chapter
contents_empty = No matching chapters.
chapter_percent = { $percent } through chapter

# Catalog discovery and recovery.
catalog_empty = Add a catalog to start exploring.
catalog_no_results = No results here. Try another search or go back to browse.
retry = Try again

# Catalog shelves, facets and book availability.
see_all = See all
catalog_total = { $count } books
search_results = Results for “{ $query }”
sort_filter = Sort and filter
facet_count = { $facet } ({ $count })
facet_choice = { $group }: { $facet }
more_by = More by { $author }
book_by_author = { $title } by { $author }
epub_checking = Checking for an EPUB edition…
unavailable_account = This catalog lends or sells this book through an account. Stanza Redux downloads open EPUB books only.
unavailable_pdf = This catalog offers this book only as a PDF.
unavailable_audio = This catalog offers this book only as an audiobook.
unavailable_other = This catalog offers no EPUB edition of this book.
view_on_web = View on website

settings_sync = Sync
dav_title = Synchronization
dav_endpoint = Server collection URL
dav_username = Username
dav_password = Password or app password
dav_connect = Verify and save
dav_help = Use the same WebDAV folder on each device to share books, bookmarks, and reading positions.
dav_more_info = More info
dav_missing_folder = The server could not find the sync folder. Create it on the server or enter the URL of an existing folder.
dav_invalid_url = Enter an HTTPS folder URL without a username, password, query, or fragment.
dav_check_folder = Checking the sync folder (PROPFIND)
dav_check_overwrite = Checking overwrite protection (PUT, If-None-Match)
dav_test_file = Testing folder access ({ $method })
dav_open_library = Opening the remote library
dav_keychain_failed = Could not access the password in device storage.
dav_error_code = Error code { $code }
dav_detail = { $operation } · { $reason }
dav_ready = Library synchronized
dav_failed = Sync could not finish. Check the connection, account, and available storage.
dav_manual_limited_networks = Allow limited networks
dav_manual_limited_networks_note = Allow manual sync on cellular, personal hotspots and in Low Data Mode. Automatic sync waits for an unrestricted network.
dav_restricted_manual = Automatic sync is waiting for an unrestricted network. Choose “{ $action }” to sync now.
dav_sync_now = Sync now
dav_offline = Keep all books offline
dav_credentials = Check your WebDAV username, password, and write permissions.
dav_capacity = The WebDAV server is out of storage space.
dav_choose_position = Resume from which reading position?
dav_location = Chapter { $chapter } · { $percent }
permission_biometrics = Unlock the WebDAV account password stored on this device.
dav_base_url = WebDAV server URL
dav_app_folder = App folder
dav_invalid_address = Enter a valid HTTPS server URL and a relative folder path. Leave the folder empty to use the server URL directly.
dav_create_folder = Creating the app folder (MKCOL)
dav_metered = Sync is waiting for an unmetered network.
dav_data_saver = Sync is paused while data saving is active on this network.
dav_cellular = This device does not allow cellular data for this connection.
dav_server_section = Server
dav_account_section = Account
dav_not_connected = Connect to synchronize your library.
dav_checking = Checking your connection…
dav_sync_metadata = Synchronizing books, bookmarks, and reading positions…
dav_sync_description = Updating details for “{ $title }”…
dav_uploading = Uploading “{ $title }”…
dav_downloading = Downloading “{ $title }”…
dav_finishing = Finishing synchronization…
dav_book_count = Book { $current } of { $total }

dav_remove_scope = Remove it only from this device, or also delete the server copy and remove it from your other synchronized libraries?
dav_remove_local = This device only
dav_remove_server = This device and server

reader_update_failed = Could not update the book reader.
error_details = Technical details: { $details }

# Server-authored plain text from the localized censorship registry.
cover_restriction_message = { $message }
edition_file_details = Edition and file details
read_aloud_speed = Read-aloud speed
read_aloud = Read aloud
pause_reading = Pause reading aloud
resume_reading = Resume reading aloud
speech_failed = The speech engine could not read this passage.
