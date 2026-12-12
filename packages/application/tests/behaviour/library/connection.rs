use crate::fakes::{clock, library, store};
use speechify_application::library::Library;

#[test]
fn a_library_opens_its_folder_and_names_where_things_live() {
    let dir = speechify_core::testing::temp_dir("library-open").join("nested");
    let library = Library::open(&dir, clock).unwrap();
    assert!(dir.join("speechify.db").exists());
    assert_eq!(library.database(), dir.join("speechify.db"));
    assert_eq!(library.data_dir(), dir);
    assert_eq!(library.models_dir(), dir.join("models"));
    assert_eq!(library.audio_dir(), dir.join("audio"));
}

#[test]
fn what_the_library_saves_is_in_its_database() {
    let library = library("library-database");
    library.save_note(None, "Plan", "Ship it").unwrap();
    assert_eq!(store(&library).notes().unwrap()[0].title, "Plan");
}

#[test]
fn a_library_cannot_open_where_a_file_is_in_the_way() {
    let file = speechify_core::testing::temp_dir("library-file").join("taken");
    std::fs::write(&file, "").unwrap();
    assert!(Library::open(&file, clock)
        .err()
        .unwrap()
        .starts_with("Could not create"));
}

#[test]
fn a_library_cannot_open_a_database_that_is_not_one() {
    let dir = speechify_core::testing::temp_dir("library-corrupt");
    std::fs::create_dir(dir.join("speechify.db")).unwrap();
    assert!(Library::open(&dir, clock).is_err());
}
