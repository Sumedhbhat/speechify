use crate::fakes::{library, store};

#[test]
fn words_added_by_hand_are_listed_and_removed() {
    let library = library("library-words");
    library.add_word("sumed", "Sumedh").unwrap();
    let words = library.dictionary().unwrap();
    assert_eq!((words[0].term.as_str(), words[0].source.as_str()), ("Sumedh", "manual"));
    library.remove_word(words[0].id).unwrap();
    assert!(library.dictionary().unwrap().is_empty());
}

#[test]
fn an_accepted_suggestion_joins_the_dictionary_as_learned() {
    let library = library("library-suggest-accept");
    store(&library).suggest("tory", "Tauri", 3).unwrap();
    let suggestion = library.suggestions().unwrap()[0].id;
    library.resolve_suggestion(suggestion, true).unwrap();
    assert!(library.suggestions().unwrap().is_empty());
    assert_eq!(library.dictionary().unwrap()[0].term, "Tauri");
    assert_eq!(library.dictionary().unwrap()[0].source, "teacher");
}

#[test]
fn a_rejected_suggestion_leaves_the_dictionary_alone() {
    let library = library("library-suggest-reject");
    store(&library).suggest("tory", "Tauri", 3).unwrap();
    let suggestion = library.suggestions().unwrap()[0].id;
    library.resolve_suggestion(suggestion, false).unwrap();
    assert!(library.suggestions().unwrap().is_empty());
    assert!(library.dictionary().unwrap().is_empty());
}

#[test]
fn snippets_are_saved_edited_listed_and_deleted() {
    let library = library("library-snippets");
    let id = library.save_snippet(None, "my email", "me@example.com").unwrap();
    assert_eq!(library.snippets().unwrap()[0].expansion, "me@example.com");
    library.save_snippet(Some(id), "my email", "you@example.com").unwrap();
    assert_eq!(library.snippets().unwrap()[0].expansion, "you@example.com");
    library.delete_snippet(id).unwrap();
    assert!(library.snippets().unwrap().is_empty());
}
