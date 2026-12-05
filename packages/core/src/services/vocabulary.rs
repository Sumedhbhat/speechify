use crate::context::Category;
use crate::store::{Rules, Store};

#[derive(Debug, Clone)]
pub struct Vocabulary {
    pub rules: Rules,
    pub terms: Vec<String>,
    pub examples: Vec<(String, String)>,
}

impl Vocabulary {
    pub fn read(store: &Store, category: Category, for_model: bool) -> Vocabulary {
        Vocabulary {
            rules: store.replacement_rules(),
            terms: if for_model { store.vocabulary() } else { vec![] },
            examples: if for_model { store.examples(category, 3) } else { vec![] },
        }
    }
}
