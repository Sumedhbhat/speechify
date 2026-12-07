use crate::fakes::{clock, library};

#[test]
fn notes_are_saved_edited_listed_and_deleted() {
    let library = library("library-notes");
    let id = library.save_note(None, "Title", "Body").unwrap();
    let notes = library.notes().unwrap();
    assert_eq!((notes[0].title.as_str(), notes[0].body.as_str()), ("Title", "Body"));
    assert_eq!(notes[0].updated_at, clock().now);
    assert_eq!(library.save_note(Some(id), "Title", "New body").unwrap(), id);
    assert_eq!(library.notes().unwrap()[0].body, "New body");
    assert_eq!(library.notes().unwrap().len(), 1);
    library.delete_note(id).unwrap();
    assert!(library.notes().unwrap().is_empty());
}
