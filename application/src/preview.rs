use crate::library::Library;
use speechify_core::context::{categorize, Target};
use speechify_core::llm::{Chat, Rewriter};
use speechify_core::pipeline;
use std::time::Duration;

impl Library {
    pub fn try_format(&self, text: &str, app: &str) -> String {
        // Formatting may wait for the language server. Do not hold the UI DB
        // mutex: the dictation worker also needs it to place the bar.
        let Ok(store) = self.connect() else {
            return String::new();
        };
        let settings = store.settings();
        let target = Target {
            app: app.into(),
            process: String::new(),
            title: String::new(),
        };
        let category = categorize(&target, &store.rules());
        let model = Chat::new(
            &settings.rewrite.url,
            &settings.rewrite.key,
            &settings.rewrite.model,
            Duration::from_secs(settings.rewrite.timeout_ms.div_ceil(1000).max(1)),
        );
        let rewriter = settings.rewrite.enabled.then_some(&model as &dyn Rewriter);
        pipeline::compose(text, &target, category, &settings, &store, rewriter)
            .map(|composed| composed.text)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use crate::library::tests::library;

    #[test]
    fn formats_with_the_users_settings() {
        let library = library("preview");
        let mut settings = library.settings();
        settings.rewrite.enabled = false;
        library.save_settings(&settings, |_| Ok(())).unwrap();
        assert_eq!(library.try_format("um hello there", "Slack"), "Hello there");
        assert_eq!(library.try_format("", "Slack"), "");

        std::fs::remove_file(library.data_dir().join("speechify.db")).unwrap();
        std::fs::create_dir(library.data_dir().join("speechify.db")).unwrap();
        assert_eq!(library.try_format("hello", "Slack"), "", "no database, no preview");
    }
}
