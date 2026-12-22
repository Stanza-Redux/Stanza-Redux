// SPDX-License-Identifier: GPL-2.0-or-later
//! Export the bundled book for browser-level layout/security regression tests.
fn main() {
    let book = dayapp::epub::parse(
        &std::fs::read(std::env::args().nth(1).expect("EPUB fixture path"))
            .expect("read the EPUB fixture"),
    )
    .expect("the fixture is a valid EPUB");
    // Test harness fixture only: the app never sends these resources in stanza.load.
    let mut fixture = serde_json::to_value(&book).expect("a book manifest serializes to JSON");
    fixture["assets"] = serde_json::Value::Object(
        book.resources
            .iter()
            .map(|(path, mime)| {
                let bytes = book
                    .resource(path)
                    .expect("every listed resource is readable");
                let data = day_process::base64::encode(&bytes);
                (
                    path.clone(),
                    serde_json::json!({"mime": mime, "data": data}),
                )
            })
            .collect(),
    );
    println!("{fixture}");
}
