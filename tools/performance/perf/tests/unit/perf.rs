use super::*;

fn checks(value: Value) -> Checks {
    serde_json::from_value(value).unwrap()
}

#[test]
fn find_matches_whole_words_only() {
    assert!(find("Meet at 3 tomorrow", "3"));
    assert!(!find("Meet at 13 tomorrow", "3"));
    assert!(find("Hi Priya, thanks", "hi priya,"));
    assert!(find("Ship it?", "?"));
    assert!(!find("the latest master branch", "latest branch"));
    assert!(find("git push --force", "--force"));
}

#[test]
fn lists_are_told_apart() {
    assert!(numbered("1. Buy milk"));
    assert!(numbered("  12) Pay"));
    assert!(!numbered("1.5 litres"));
    assert!(!numbered("2024 was good"));
    assert!(bulleted("- tea"));
    assert!(bulleted("• rice"));
    assert!(!bulleted("-5 degrees"));
}

#[test]
fn list_checks_count_items_and_reject_mixed_lists() {
    let numbered_three = checks(json!({"list": "numbered", "items": 3}));
    assert!(failures("Plan:\n1. A\n2. B\n3. C", &numbered_three).is_empty());
    assert_eq!(failures("1. A\n2. B", &numbered_three), ["expected 3 items, got 2"]);
    assert_eq!(
        failures("1. A\n- B\n2. C", &numbered_three),
        ["expected numbered list, got mixed"]
    );
    assert_eq!(
        failures("A, B and C.", &numbered_three),
        ["expected numbered list, got none"]
    );
    assert!(failures("Just prose.", &checks(json!({"list": "none"}))).is_empty());
}

#[test]
fn text_checks_report_every_failure() {
    let c = checks(json!({"contains": [["six", "6"], "table"], "absent": ["four"]}));
    assert!(failures("Book a table for 6.", &c).is_empty());
    assert_eq!(
        failures("Book four seats.", &c),
        ["missing six or 6", "missing table", "still has \"four\""]
    );
    assert_eq!(
        failures("Okay.", &checks(json!({"equals": "Okay"}))),
        ["expected exactly \"Okay\""]
    );
}

#[test]
fn paragraphs_and_lines_are_counted() {
    let c = checks(json!({"paragraphs": 3, "min_lines": 3}));
    assert!(failures("Hi team\n\nThe build is green.\n\nThanks", &c).is_empty());
    assert_eq!(
        failures("Hi team\nThanks", &c),
        ["expected 3 paragraphs, got 1", "expected at least 3 lines, got 2"]
    );
}

#[test]
fn scenarios_with_mistakes_are_refused() {
    let scenario = |checks: Value| -> std::result::Result<Scenario, serde_json::Error> {
        serde_json::from_value(json!({"id": "a", "kind": "lists", "raw": "x", "checks": checks}))
    };
    assert!(scenario(json!({"absnt": ["x"]})).is_err());
    let refused = |checks: Value| validate(&[scenario(checks).unwrap()]).unwrap_err();
    assert!(refused(json!({})).contains("no checks"));
    assert!(refused(json!({"items": 3})).contains("items without"));
    assert!(refused(json!({"list": "none", "items": 2})).contains("items without"));
    assert!(refused(json!({"list": "bullet"})).contains("not numbered"));
    assert!(refused(json!({"contains": [3]})).contains("contains entry"));
    assert!(refused(json!({"contains": [[]]})).contains("contains entry"));
    assert!(refused(json!({"absent": [""]})).contains("empty absent"));
    let twice = [
        scenario(json!({"list": "none"})).unwrap(),
        scenario(json!({"list": "none"})).unwrap(),
    ];
    assert!(validate(&twice).unwrap_err().contains("appears twice"));
    let mut odd = scenario(json!({"list": "none"})).unwrap();
    odd.category = "chat".into();
    assert!(validate(&[odd]).unwrap_err().contains("unknown category"));
}

#[test]
fn every_scenario_in_the_suite_is_valid() {
    let scenarios: Vec<Scenario> = serde_json::from_str(include_str!("../../scenarios.json")).unwrap();
    validate(&scenarios).unwrap();
    assert!(scenarios.len() >= 30);
}

#[test]
fn percentiles_pick_the_nearest_rank() {
    assert_eq!(median(&[]), 0.0);
    assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
    assert_eq!(
        percentile(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0], 0.9),
        9.0
    );
}
