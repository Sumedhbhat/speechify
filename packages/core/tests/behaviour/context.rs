use speechify_core::context::*;
use speechify_core::settings::{Style, Styles};

fn target(app: &str, process: &str, title: &str) -> Target {
    Target {
        app: app.into(),
        process: process.into(),
        title: title.into(),
    }
}

#[test]
fn recognises_native_apps() {
    let cases = [
        ("Slack", "slack.exe", "general", Category::Work),
        ("WhatsApp", "", "", Category::Personal),
        ("Microsoft Outlook", "OUTLOOK.EXE", "", Category::Email),
        ("Cursor", "Cursor.exe", "main.rs", Category::Code),
        ("Windows Terminal", "WindowsTerminal.exe", "", Category::Terminal),
        ("Claude", "", "", Category::Assistant),
        ("Notion", "", "", Category::Document),
        ("Calculator", "calc.exe", "", Category::Other),
    ];
    for (app, process, title, expected) in cases {
        assert_eq!(categorize(&target(app, process, title), &[]), expected, "{app}");
    }
}

#[test]
fn browsers_are_classified_by_title() {
    let chrome = |title| categorize(&target("Google Chrome", "chrome.exe", title), &[]);
    assert_eq!(chrome("Inbox (3) - asha@gmail.com - Gmail"), Category::Email);
    assert_eq!(chrome("WhatsApp"), Category::Personal);
    assert_eq!(chrome("Pull requests · GitHub"), Category::Code);
    assert_eq!(chrome("Quarterly plan - Google Docs"), Category::Document);
    assert_eq!(chrome("ChatGPT"), Category::Assistant);
    assert_eq!(chrome("Cricket scores"), Category::Other);
}

#[test]
fn user_rules_win() {
    let rules = [
        Rule {
            pattern: " ".into(),
            category: Category::Email,
        },
        Rule {
            pattern: "Slack".into(),
            category: Category::Personal,
        },
    ];
    assert_eq!(categorize(&target("Slack", "", ""), &rules), Category::Personal);
    assert_eq!(
        categorize(&target("Chrome", "", "Team Slack"), &rules),
        Category::Personal
    );
    assert_eq!(categorize(&target("Zoom", "", ""), &rules), Category::Work);
}

#[test]
fn category_behaviour() {
    let styles = Styles {
        personal: Style::VeryCasual,
        work: Style::Casual,
        email: Style::Excited,
        other: Style::Formal,
    };
    assert_eq!(Category::Personal.style(&styles), Style::VeryCasual);
    assert_eq!(Category::Work.style(&styles), Style::Casual);
    assert_eq!(Category::Email.style(&styles), Style::Excited);
    assert_eq!(Category::Assistant.style(&styles), Style::Formal);
    assert!(Category::Code.literal() && Category::Terminal.literal() && !Category::Document.literal());
    assert_eq!(Category::Terminal.paste_keys(Os::Linux), PasteKeys::WithShift);
    assert_eq!(Category::Terminal.paste_keys(Os::Mac), PasteKeys::Standard);
    assert_eq!(Category::Code.paste_keys(Os::Windows), PasteKeys::ShiftInsert);
    let labels: std::collections::HashSet<_> = [
        Category::Personal,
        Category::Work,
        Category::Email,
        Category::Code,
        Category::Terminal,
        Category::Assistant,
        Category::Document,
        Category::Other,
    ]
    .map(Category::label)
    .into();
    assert_eq!(labels.len(), 8);
    assert!([Os::Windows, Os::Mac, Os::Linux].contains(&Os::current()));
}

#[test]
fn slow_apps_get_a_longer_clipboard_restore() {
    assert_eq!(
        restore_delay_ms(&target("Remote Desktop Connection", "mstsc.exe", ""), Os::Windows),
        5000
    );
    assert_eq!(restore_delay_ms(&target("Outlook", "", ""), Os::Windows), 3000);
    assert_eq!(restore_delay_ms(&target("Notes", "", ""), Os::Mac), 1500);
    assert_eq!(restore_delay_ms(&target("Notepad", "", ""), Os::Windows), 700);
}

#[test]
fn vscode_bundle_id_selects_literal_code_formatting() {
    let category = categorize(&target("Code", "com.microsoft.VSCode", "main.rs"), &[]);
    assert_eq!(category, Category::Code);
    assert!(category.literal());
}
