use speechify_core::context::{Category, Target};
use speechify_core::llm::Scripted;
use speechify_core::pipeline::compose_guarded;
use speechify_core::services::{RewriteCircuit, Vocabulary};
use speechify_core::settings::Settings;
use speechify_core::store::{Clock, Store};

const NOW: Clock = Clock {
    now: 1_800_000_000,
    offset_min: 330,
};

fn stocked() -> Store {
    let store = Store::memory();
    store.add_word("sumit", "Sumedh", "manual", NOW).unwrap();
    store.add_word("", "kubectl", "manual", NOW).unwrap();
    store.save_snippet(None, "my email", "me@example.com").unwrap();
    store
        .add_example(Category::Work, "uh ping me", "Ping me.", NOW)
        .unwrap();
    store
        .add_example(Category::Email, "dear sir", "Dear Sir,", NOW)
        .unwrap();
    store
}

#[test]
fn the_vocabulary_always_has_the_users_corrections_and_snippets() {
    let store = stocked();
    let vocabulary = Vocabulary::read(&store, Category::Work, false);
    let from: Vec<&str> = vocabulary
        .rules
        .replacements
        .iter()
        .map(|rule| rule.from.as_str())
        .collect();
    assert_eq!(from.len(), 3);
    assert!(from.contains(&"sumit") && from.contains(&"kubectl") && from.contains(&"my email"));
    assert!(vocabulary.terms.is_empty() && vocabulary.examples.is_empty());
}

#[test]
fn the_vocabulary_for_the_model_adds_terms_and_examples_with_the_categorys_first() {
    let store = stocked();
    let vocabulary = Vocabulary::read(&store, Category::Work, true);
    assert_eq!(vocabulary.rules, store.replacement_rules());
    let mut terms = vocabulary.terms.clone();
    terms.sort();
    assert_eq!(terms, ["Sumedh", "kubectl"]);
    let first: Vec<&str> = vocabulary.examples.iter().map(|(raw, _)| raw.as_str()).collect();
    assert_eq!(first, ["uh ping me", "dear sir"]);
    let email = Vocabulary::read(&store, Category::Email, true);
    assert_eq!(email.examples[0], ("dear sir".to_string(), "Dear Sir,".to_string()));
}

#[test]
fn the_circuit_cools_after_two_failures_in_a_row_and_a_success_resets_it() {
    let store = Store::memory();
    let settings = Settings::default();
    let target = Target::default();
    let llm = Scripted::new(vec![
        Err("down".into()),
        Ok("Tell them about the launch tomorrow.".into()),
        Err("down".into()),
        Err("down".into()),
    ]);
    let mut circuit = RewriteCircuit::default();
    assert_eq!((circuit.failures(), circuit.cooling(0)), (0, false));
    let compose = |circuit: &mut RewriteCircuit, now| {
        compose_guarded(
            "tell them about the launch tomorrow",
            &target,
            Category::Work,
            &settings,
            &store,
            Some(&llm),
            (circuit, now),
        )
        .unwrap()
    };
    compose(&mut circuit, 0);
    assert_eq!((circuit.failures(), circuit.cooling(1)), (1, false));
    assert!(compose(&mut circuit, 1).rewritten);
    assert_eq!((circuit.failures(), circuit.retry_at_ms), (0, 0));
    compose(&mut circuit, 2);
    compose(&mut circuit, 3);
    assert_eq!((circuit.failures(), circuit.retry_at_ms), (2, 60_003));
    assert!(circuit.cooling(60_002) && !circuit.cooling(60_003));
}
