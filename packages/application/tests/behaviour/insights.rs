use speechify_application::insights::Insights;
use speechify_application::library::Library;
use speechify_core::context::Category;
use speechify_core::store::{Clock, Dictation, Outcome};
use speechify_core::testing::dictation;

const DAY: i64 = 20_467;
const NOW: Clock = Clock {
    now: DAY * 86_400 + 4 * 3600 + 1800,
    offset_min: 330,
};

fn now() -> Clock {
    NOW
}

fn insights_on(clock: fn() -> Clock, rows: &[Dictation]) -> Insights {
    let library = Library::open(&speechify_core::testing::temp_dir("insights"), clock).unwrap();
    let store = crate::fakes::store(&library);
    for row in rows {
        let id = store.add_dictation(row).unwrap();
        if let Some(wer) = row.teacher_wer {
            store.save_review(id, "", "", wer, clock()).unwrap();
        }
    }
    library.insights().unwrap()
}

fn figures(rows: &[Dictation]) -> Insights {
    insights_on(now, rows)
}

fn at(days_ago: i64, text: &str, app: &str) -> Dictation {
    dictation(text, app, NOW.now - days_ago * 86_400)
}

#[test]
fn the_calendar_ends_today_in_the_users_time_zone() {
    let days = figures(&[]).days;
    assert_eq!(days.last().unwrap().date, "2026-01-14");
    assert_eq!(days[days.len() - 2].date, "2026-01-13");
}

#[test]
fn the_calendar_knows_leap_days_and_days_before_1970() {
    fn leap_day() -> Clock {
        Clock {
            now: 19_782 * 86_400,
            offset_min: 0,
        }
    }
    fn first_day() -> Clock {
        Clock { now: 0, offset_min: 0 }
    }
    assert_eq!(insights_on(leap_day, &[]).days.last().unwrap().date, "2024-02-29");
    let days = insights_on(first_day, &[]).days;
    assert_eq!(days.last().unwrap().date, "1970-01-01");
    assert_eq!(days[days.len() - 2].date, "1969-12-31");
}

#[test]
fn an_empty_history_has_no_figures_but_a_full_calendar() {
    let insights = figures(&[]);
    assert_eq!(
        (insights.words, insights.wpm, insights.streak, insights.median_ms),
        (0, 0, 0, 0)
    );
    assert_eq!(insights.accuracy, None);
    assert_eq!(insights.days.len(), 25 * 7 + 3);
    assert_eq!(insights.days.last().unwrap().date, "2026-01-14");
    assert!(insights.apps.is_empty());
}

#[test]
fn totals_speed_and_time_saved_count_only_delivered_dictations() {
    let mut slow = at(0, "one two three four five six seven eight nine ten", "Slack");
    slow.fixes = 3;
    slow.rewritten = true;
    slow.total_ms = 900;
    let cancelled = Dictation {
        outcome: Outcome::Cancelled,
        ..at(0, "ignored words here", "Slack")
    };
    let untimed = Dictation {
        speech_ms: 0,
        ..at(0, "two words", "")
    };
    let insights = figures(&[slow, cancelled, untimed]);
    assert_eq!(insights.words, 12);
    assert_eq!(insights.dictations, 2);
    assert_eq!(insights.wpm, 120);
    assert_eq!(insights.fixes, 3);
    assert_eq!(insights.minutes_saved, 0);
    assert_eq!(insights.rewritten_share, 0.5);
    assert_eq!((insights.median_ms, insights.p95_ms), (900, 900));
    assert_eq!(insights.apps[1].name, "Unknown");
    let long = Dictation {
        words: 400,
        duration_ms: 120_000,
        ..at(0, "x", "Docs")
    };
    assert_eq!(figures(&[long]).minutes_saved, 8);
}

#[test]
fn streaks_weeks_and_activity_bands_follow_the_days_spoken() {
    let mut rows = vec![
        at(1, "a b", "A"),
        at(2, "a", "A"),
        at(3, "a", "A"),
        at(5, "a", "A"),
        at(9, "a", "A"),
    ];
    rows.push(Dictation {
        words: 300,
        ..at(6, "x", "A")
    });
    rows.push(Dictation {
        words: 600,
        ..at(7, "x", "A")
    });
    rows.push(Dictation {
        words: 800,
        ..at(8, "x", "A")
    });
    let insights = figures(&rows);
    assert_eq!(insights.today_words, 0);
    assert_eq!(insights.streak, 3);
    assert_eq!(insights.longest_streak, 5);
    assert_eq!(insights.active_days, 8);
    assert_eq!(insights.week_words, 2 + 1 + 1 + 1 + 300);
    let bands: Vec<u8> = insights.days.iter().rev().take(10).map(|d| d.band).collect();
    assert_eq!(bands, vec![0, 1, 1, 1, 0, 1, 2, 3, 4, 1]);
    rows.push(at(0, "today", "A"));
    assert_eq!(figures(&rows).streak, 4);
    assert_eq!(figures(&[at(4, "old", "A")]).streak, 0);
}

#[test]
fn words_are_broken_down_by_app_category_hour_and_weekday() {
    let mut email = at(0, "a b c d e f", "Outlook");
    email.category = Category::Email;
    let mut chat = at(2, "a b", "Slack");
    chat.category = Category::Work;
    let early = Dictation {
        created_at: (DAY - 1) * 86_400 + 23 * 3600 + 1800,
        ..at(0, "a b", "Slack")
    };
    let insights = figures(&[email, chat, early]);
    assert_eq!(
        insights
            .apps
            .iter()
            .map(|s| (s.name.as_str(), s.words, s.dictations))
            .collect::<Vec<_>>(),
        vec![("Outlook", 6, 1), ("Slack", 4, 2)]
    );
    assert_eq!(insights.apps[0].share, 0.6);
    assert_eq!(
        insights.categories.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        vec!["Email", "Other", "Work messages"]
    );
    assert_eq!(insights.hours[10], 6 + 2);
    assert_eq!(insights.hours[5], 2);
    assert_eq!(insights.weekdays, vec![2, 0, 8, 0, 0, 0, 0]);
    assert_eq!(insights.today_words, 8);
}

#[test]
fn teacher_agreement_is_never_reported_as_true_accuracy() {
    let a = Dictation {
        teacher_wer: Some(0.1),
        ..at(0, "a", "A")
    };
    let b = Dictation {
        teacher_wer: Some(0.3),
        ..at(0, "b", "A")
    };
    let c = Dictation {
        teacher_wer: Some(4.0),
        ..at(0, "c", "A")
    };
    let insights = figures(&[a.clone(), b, at(0, "c", "A")]);
    assert_eq!(insights.reviewed, 2);
    assert!((insights.teacher_agreement.unwrap() - 0.8).abs() < 1e-9);
    assert_eq!(figures(&[a, c]).teacher_agreement, Some(0.0));
    assert_eq!(insights.accuracy, None);
    let json = serde_json::to_value(insights).unwrap();
    assert!(json["accuracy"].is_null());
    assert_eq!(json["teacher_agreement"], 0.8);
}

#[test]
fn command_speed_counts_spoken_instruction_not_generated_output() {
    let command = Dictation {
        command: true,
        raw: "make it shorter".into(),
        words: 100,
        speech_ms: 1500,
        ..at(0, "generated text", "Notes")
    };
    let ordinary = Dictation {
        words: 7,
        speech_ms: 3500,
        ..at(0, "ordinary words", "Notes")
    };
    let insights = figures(&[command, ordinary]);
    assert_eq!(insights.wpm, 120);
    assert_eq!(insights.words, 107);
    assert_eq!(insights.apps[0].words, 107);
}
