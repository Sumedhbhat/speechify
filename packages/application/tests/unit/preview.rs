use crate::library::tests::{library, with_missing_data_dir};

#[test]
fn formats_with_the_users_settings() {
    let library = library("preview");
    let mut settings = library.settings();
    settings.rewrite.enabled = false;
    library.save_settings(&settings, |_| Ok(())).unwrap();
    assert_eq!(library.try_format("um hello there", "Slack"), "Hello there");
    assert_eq!(library.try_format("", "Slack"), "");

    let library = with_missing_data_dir(library);
    assert_eq!(library.try_format("hello", "Slack"), "", "no database, no preview");
}
