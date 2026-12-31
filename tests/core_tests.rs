use rust_android_studio::editor::document::Document;

#[test]
fn rope_document_round_trips_text() {
    let document = Document::from_text("Hello, Android!");
    assert_eq!(document.to_string(), "Hello, Android!");
    assert_eq!(document.len_chars(), 15);
}

#[test]
fn empty_document_is_empty() {
    assert!(Document::new().is_empty());
}
