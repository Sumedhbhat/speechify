use crate::context::{Category, Target};
use crate::settings::{Cleanup, NumberSystem, Spelling, Style};

pub struct Brief<'a> {
    pub level: Cleanup,
    pub style: Style,
    pub category: Category,
    pub spelling: Spelling,
    pub numbers: NumberSystem,
    pub target: &'a Target,
    pub vocabulary: &'a [String],
    pub examples: &'a [(String, String)],
    pub before: &'a str,
}

const BEFORE_CHARS: usize = 400;

#[cfg_attr(feature = "fakes", visibility::make(pub))]
const CLEANUP: &str = include_str!("../prompts/cleanup.txt");

pub fn cleanup_prompt(raw: &str, brief: &Brief) -> (String, String) {
    let intro = CLEANUP.lines().next().unwrap_or_default().trim_end();
    let mut rules: Vec<String> = CLEANUP
        .lines()
        .filter_map(|line| line.trim_end().strip_prefix("- "))
        .map(str::to_string)
        .collect();
    if brief.level == Cleanup::Medium {
        for rule in rules
            .iter_mut()
            .filter(|rule| rule.starts_with("Keep the speaker's own words"))
        {
            *rule = "Keep the speaker's meaning and every fact. You may tighten wordy or repetitive phrasing, but do not add content.".into();
        }
    }
    rules.push(match brief.numbers {
        NumberSystem::Indian => "Write numbers as digits where natural, the Indian way: lakh and crore, ₹ for rupees, and grouping such as 2,50,000.".into(),
        NumberSystem::International => "Write numbers as digits where natural, grouped in thousands such as 250,000.".into(),
    });
    if brief.category.literal() {
        rules.push("This goes into a code editor or terminal. Keep commands, flags, paths and identifiers exactly: \"dash dash force\" is \"--force\", \"underscore\" is \"_\". Do not change spelling or add a closing full stop to commands.".into());
    } else {
        if brief.spelling == Spelling::Indian {
            rules.push("Use Indian English spelling (colour, organise, centre) and keep Indian English words and names as spoken.".into());
        }
        let tone = match brief.style {
            Style::Formal => "proper capitals and full punctuation",
            Style::Casual => "relaxed; capitals, light punctuation",
            Style::VeryCasual => "very casual, like texting a friend; light punctuation",
            Style::Excited => "upbeat and warm",
        };
        rules.push(format!("Destination: {}. Tone: {tone}.", brief.category.label()));
        if brief.category == Category::Email {
            rules.push(
                "For an email, put the greeting and the sign-off on their own lines, only if the speaker said them."
                    .into(),
            );
        }
    }
    let mut system = format!("{intro}\n\nRules:\n");
    for rule in &rules {
        system.push_str(&format!("- {rule}\n"));
    }
    if !brief.vocabulary.is_empty() {
        let terms: Vec<&str> = brief.vocabulary.iter().take(150).map(String::as_str).collect();
        system.push_str(&format!(
            "\nVOCABULARY (use these exact spellings when the speaker says them): {}\n",
            terms.join(", ")
        ));
    }
    if !brief.examples.is_empty() {
        system.push_str("\nExamples of this user's dictations and the ideal result:\n");
        for (heard, ideal) in brief.examples {
            system.push_str(&format!("RAW: {heard}\nRESULT: {ideal}\n\n"));
        }
    }
    let mut user = String::new();
    if !brief.target.app.is_empty() {
        user.push_str(&format!("CONTEXT: typing into {}", brief.target.app));
        if !brief.target.title.is_empty() {
            let title: String = brief.target.title.chars().take(120).collect();
            user.push_str(&format!(", window \"{title}\""));
        }
        user.push_str("\n\n");
    }
    let before = brief.before.trim();
    if !before.is_empty() {
        let skip = before.chars().count().saturating_sub(BEFORE_CHARS);
        let tail: String = before.chars().skip(skip).collect();
        let ellipsis = if skip > 0 { "…" } else { "" };
        user.push_str(&format!(
            "EARLIER (already typed; context only, do not repeat it):\n<<<\n{ellipsis}{tail}\n>>>\n\nClean up only what follows. Continue a numbered list if RAW continues it.\n\n"
        ));
    }
    user.push_str(&format!("RAW:\n<<<\n{raw}\n>>>"));
    (system.trim_end().to_string(), user)
}

pub fn command_prompt(selected: &str, instruction: &str, vocabulary: &[String]) -> (String, String) {
    let mut system = String::from(
        "You edit text by voice command. Apply INSTRUCTION to TEXT and return only the replacement text: no preface, no quotes, no explanation, no markdown fences. Keep the language and anything the instruction does not ask you to change. If TEXT is empty, write what INSTRUCTION asks for.",
    );
    if !vocabulary.is_empty() {
        system.push_str(&format!("\nKnown spellings: {}", vocabulary.join(", ")));
    }
    (
        system,
        format!("INSTRUCTION: {instruction}\n\nTEXT:\n<<<\n{selected}\n>>>"),
    )
}
