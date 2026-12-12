#![cfg(target_os = "linux")]

mod support;

use speechify_os::focus::{self, Editable, Window};
use support::App;

#[test]
fn the_active_window_names_its_app_process_and_title() {
    let _serial = support::serial();
    let app = App::open("Notepad", "Shopping list");
    let process = std::env::current_exe()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        focus::active_window(),
        Some(Window {
            app: "Notepad".into(),
            process,
            title: "Shopping list".into(),
        })
    );
    app.forget_active_window();
    assert_eq!(focus::active_window(), None);
}

#[test]
fn whether_a_text_box_has_focus_is_unknown_on_linux() {
    assert_eq!(focus::editable(), Editable::Unknown);
}
