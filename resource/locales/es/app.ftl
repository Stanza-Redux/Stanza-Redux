# SPDX-License-Identifier: CC-BY-SA-4.0

app_title = Stanza Redux
language_name = Español
library = Biblioteca
catalogs = Catálogos
reader = Leer
settings = Ajustes
error = No se pudo completar:
loading = Cargando…
downloading = Descargando…
chapter = Capítulo
cancel = Cancelar
library_title = Tu próximo capítulo
library_hint = Los libros descargados permanecen en este dispositivo para leer sin conexión.
read = Leer
delete = Eliminar
catalog_url = URL del catálogo OPDS
go = Abrir
save = Guardar catálogo
back = Atrás
search = Buscar
details = Detalles del libro
next_results = Más resultados
download = Descargar EPUB
previous = Anterior
next = Siguiente
reader_empty = Elige un libro de tu biblioteca o descarga uno de un catálogo.
font_size = Tamaño del texto
margins = Márgenes laterales
vertical_margin = Margen vertical
line_height = Interlineado
theme = Tema
light = Claro
sepia = Sepia
dark = Oscuro
font = Tipo de letra
columns = Columnas
columns_hint = Las ventanas anchas usan dos columnas; las pantallas estrechas siempre muestran una.
import = Importar EPUB
too_large = Este libro supera el límite de 64 MB.
serif = Con serifa
sans = Sin serifa
mono = Monoespaciada
font_montserrat = Montserrat
font_noto_sans = Noto Sans
font_noto_serif = Noto Serif
custom = Personalizado
paper_color = Color del papel personalizado
ink_color = Color del texto personalizado
custom_hint = Elige el tema Personalizado para usar estos colores.
back_library = Biblioteca
contents = Índice
done = Listo
reader_gestures = Toca los bordes o desliza para pasar de página. Toca el centro para ver los controles.
view_menu = Ver
manage = Gestionar
search_library = Buscar en tu biblioteca
recent = Añadidos recientemente
title_sort = Título
author_sort = Autor
language = Idioma
database_unavailable = Base de datos no disponible. Reinicia la aplicación o comprueba el espacio disponible.
forward = Adelante
browse = Explorar
manage_catalogs = Gestionar catálogos
catalog_name = Nombre del catálogo
add_catalog = Añadir catálogo OPDS
catalog_exists = Este catálogo ya está en tu lista.
remove_catalog = Eliminar catálogo
catalog_manager_touch_hint = Mantén pulsado un catálogo para moverlo. Tócalo para editarlo o eliminarlo.
catalog_manager_desktop_hint = Arrastra los catálogos para reordenarlos. Haz doble clic en uno para editarlo.
choose_publication = Selecciona un libro para ver sus detalles.
genre = Género
publisher = Editorial
published = Publicado
series = Serie
contributors = Colaboradores
bookshelves = Estanterías
subjects = Temas
role_translator = Traducción
role_editor = Edición
role_illustrator = Ilustración
role_artist = Arte
role_narrator = Narración
download_size = Descargar EPUB · { $size }
identifier = Identificador
rights = Derechos
updated = Actualizado
format = Formato
pages = Páginas
chapters = Capítulos
file_size = Tamaño del archivo
about_book = Acerca del libro
book_information = Información del libro
open_book = Abrir libro
justified = Texto justificado
hyphenation = División de palabras
hide_status_bar = Ocultar la barra de estado
left_tap_advances = Tocar a la izquierda avanza
paragraph_spacing = Espaciado entre párrafos
typography = Tipografía
page_layout = Diseño de página
settings_reading = Lectura
settings_reader_theme = Tema de lectura
settings_controls = Controles
error_status = No se pudo completar: { $message }
operation_failed = No se pudo completar la operación. Inténtalo de nuevo.
network_failed = No se pudo conectar. Comprueba tu conexión e inténtalo de nuevo.
http_failed = El servidor devolvió HTTP { $status }.
download_limit = La descarga supera el tamaño permitido.
download_progress = Descargando… { $received } MB
download_progress_total = Descargando… { $received } / { $total } MB
file_size_mb = { $size } MB
format_epub = EPUB
column_one = 1
column_two = 2
language_english = English
language_french = Français
position_text = Capítulo { $chapter }/{ $chapters } · { $page }/{ $pages }
appearance_glyph = Aa
epub_invalid = Este archivo no es un libro EPUB válido.
epub_resources_limit = Este EPUB contiene demasiados recursos.
epub_unsafe_path = Este EPUB contiene una ruta de recurso insegura.
epub_size_limit = Este EPUB supera el límite de tamaño de recursos.
epub_resource_missing = Falta un recurso necesario para este EPUB.
epub_package_missing = Falta el documento de paquete del EPUB.
epub_chapter_missing = Falta un capítulo necesario para este EPUB.
epub_no_chapters = Este EPUB no contiene capítulos legibles.
epub_encryption_invalid = Este EPUB contiene información de cifrado no válida.
epub_font_invalid = Una fuente incrustada en este EPUB no es válida o no está disponible.
epub_drm = No se admiten libros EPUB protegidos con DRM.
catalog_http_only = Los enlaces del catálogo deben usar HTTP o HTTPS.
catalog_invalid = Este documento no es un catálogo OPDS válido.
search_invalid = No se admite el formato de búsqueda de este catálogo.
search_missing = Este catálogo no ofrece una plantilla de búsqueda.
legacy_import_failed = No se pudieron importar algunos libros de la versión anterior.
sample_unavailable = No se pudo abrir el libro de ejemplo incluido.
library_recents = Recientes
library_titles = Títulos
library_authors = Autores
library_genres = Géneros
library_recents_summary = { $n ->
    [0] Aún no se ha abierto ningún libro
    [one] { $n } libro abierto recientemente
   *[other] { $n } libros abiertos recientemente
}
library_titles_summary = { $n ->
    [0] Aún no hay libros
    [one] { $n } libro
   *[other] { $n } libros
}
library_authors_summary = { $n ->
    [0] Aún no hay autores
    [one] { $n } autor
   *[other] { $n } autores
}
library_genres_summary = { $n ->
    [0] Aún no hay géneros
    [one] { $n } género
   *[other] { $n } géneros
}
unknown_author = Autor desconocido
unknown_genre = Sin clasificar
library_no_results = Aún no hay libros aquí.
library_recents_hint = Aquí aparecen los últimos 50 libros que has abierto.
library_select_book = Selecciona un libro para ver sus detalles.
remove_book_question = ¿Eliminar este libro de tu biblioteca?
edit_catalog = Editar catálogo
validate_catalog = Validar
catalog_validation = Información del catálogo
catalog_validating = Comprobando catálogo…
catalog_validated = Catálogo verificado
catalog_counts = { $books } libros · { $links } enlaces de navegación
catalog_title = Título publicado
catalog_updated = Actualizado
catalog_description = Descripción
catalog_title_hint = Elige el nombre que aparecerá en tu lista de catálogos.
file_menu = Archivo
open_book_file = Abrir libro…
increase_font = Aumentar tamaño de letra
decrease_font = Reducir tamaño de letra
book_import_failed = No se pudo importar el libro.
bookmark_add = Marcar esta página
bookmark_remove = Eliminar marcador
bookmarks = Marcadores
bookmarks_empty = Aún no hay marcadores. Usa el botón de marcador para guardar una página.
chapter_position = Posición en el capítulo
return_position = Volver a la posición anterior
contents_search = Buscar capítulo
contents_empty = No hay capítulos coincidentes.
chapter_percent = { $percent } del capítulo

# Catalog discovery and recovery.
catalog_heading = Descubre tu próximo libro
catalog_hint = Explora catálogos independientes y añade una nueva historia a tu biblioteca.
catalog_empty = Añade un catálogo para empezar a explorar.
catalog_no_results = No hay resultados. Prueba otra búsqueda o vuelve atrás para explorar.
retry = Reintentar
refresh = Actualizar

# Catalog shelves, facets and book availability.
see_all = Ver todo
catalog_total = { $count } libros
search_results = Resultados de «{ $query }»
sort_filter = Ordenar y filtrar
facet_count = { $facet } ({ $count })
facet_choice = { $group }: { $facet }
more_by = Más de { $author }
epub_checking = Buscando una edición EPUB…
unavailable_account = Este catálogo presta o vende este libro mediante una cuenta. Stanza Redux solo descarga libros EPUB abiertos.
unavailable_pdf = Este catálogo ofrece este libro solo en PDF.
unavailable_audio = Este catálogo ofrece este libro solo como audiolibro.
unavailable_other = Este catálogo no ofrece una edición EPUB de este libro.
view_on_web = Ver en el sitio web

settings_sync = Sincronización
dav_title = Sincronización
dav_endpoint = URL de la carpeta del servidor
dav_username = Nombre de usuario
dav_password = Contraseña o contraseña de aplicación
dav_connect = Verificar y guardar
dav_help = Usa la misma carpeta WebDAV en cada dispositivo para compartir libros, marcadores y posiciones de lectura.
dav_more_info = Más información
dav_missing_folder = El servidor no encuentra la carpeta de sincronización. Créala en el servidor o introduce la URL de una carpeta existente.
dav_invalid_url = Introduce la URL HTTPS de una carpeta sin usuario, contraseña, consulta ni fragmento.
dav_check_folder = Comprobación de la carpeta de sincronización (PROPFIND)
dav_check_overwrite = Comprobación de la protección contra sobrescritura (PUT, If-None-Match)
dav_test_file = Prueba de acceso a la carpeta ({ $method })
dav_open_library = Apertura de la biblioteca remota
dav_keychain_failed = No se pudo acceder a la contraseña guardada en el dispositivo.
dav_error_code = Código de error { $code }
dav_detail = { $operation } · { $reason }
dav_ready = Biblioteca sincronizada
dav_failed = No se ha completado la sincronización. Comprueba la conexión, la cuenta y el espacio disponible.
dav_sync_now = Sincronizar ahora
dav_offline = Guardar todos los libros sin conexión
dav_credentials = Comprueba tus credenciales de WebDAV y los permisos de escritura.
dav_capacity = El servidor WebDAV se ha quedado sin espacio.
dav_choose_position = ¿Desde qué posición quieres seguir leyendo?
dav_location = Capítulo { $chapter } · { $percent }
permission_biometrics = Desbloquear la contraseña de la cuenta WebDAV guardada en este dispositivo.
dav_base_url = URL del servidor WebDAV
dav_app_folder = Carpeta de la aplicación
dav_invalid_address = Introduce una URL HTTPS válida y una ruta de carpeta relativa. Deja la carpeta vacía para usar la URL directamente.
dav_create_folder = Creación de la carpeta de la aplicación (MKCOL)
dav_metered = La sincronización espera una red de uso no medido.
dav_data_saver = La sincronización está en pausa mientras el ahorro de datos esté activo en esta red.
dav_cellular = Este dispositivo no permite datos móviles para esta conexión.
dav_server_section = Servidor
dav_account_section = Cuenta
dav_not_connected = Conéctate para sincronizar tu biblioteca.
dav_checking = Comprobando la conexión…
dav_sync_metadata = Sincronizando libros, marcadores y posiciones de lectura…
dav_sync_description = Actualizando los detalles de «{ $title }»…
dav_uploading = Subiendo «{ $title }»…
dav_downloading = Descargando «{ $title }»…
dav_finishing = Finalizando la sincronización…
dav_book_count = Libro { $current } de { $total }

dav_remove_scope = ¿Eliminarlo solo de este dispositivo, o también borrar la copia del servidor y quitarlo de las otras bibliotecas sincronizadas?
dav_remove_local = Solo este dispositivo
dav_remove_server = Este dispositivo y el servidor

reader_update_failed = No se pudo actualizar el lector de libros.
error_details = Detalles técnicos: { $details }

# Server-authored plain text from the localized censorship registry.
cover_restriction_message = { $message }
edition_file_details = Detalles de la edición y del archivo
