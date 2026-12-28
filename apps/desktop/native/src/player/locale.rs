use std::sync::{Arc, LazyLock};

use serde_json::Value;

// One registry for the settings picker, MCP input validation, search and embedded resources.
macro_rules! languages {
    ($($tag:literal),+ $(,)?) => {
        pub(super) const LANGUAGES: &[&str] = &[$($tag),+];

        fn resource(id: &str) -> &'static Arc<Value> {
            match id {
                $($tag => {
                    static DATA: LazyLock<Arc<Value>> = LazyLock::new(|| {
                        Arc::new(serde_json::from_str(include_str!(concat!("locale/", $tag, ".json")))
                            .expect(concat!("valid labels for ", $tag)))
                    });
                    &DATA
                })+
                _ => unreachable!("unresolved language"),
            }
        }
    };
}

languages!("en-US");

pub(super) fn supported(id: &str) -> bool {
    id == "system" || LANGUAGES.contains(&id)
}

/// The app speaks English. A language saved by an older version also gives English.
pub(super) fn resolve_language(language: &str) -> &'static str {
    LANGUAGES
        .iter()
        .copied()
        .find(|id| *id == language)
        .unwrap_or("en-US")
}

pub(super) fn labels(language: &str) -> Arc<Value> {
    Arc::clone(resource(resolve_language(language)))
}

pub(super) fn label(language: &str, key: &str) -> &'static str {
    key.split('.')
        .try_fold(
            resource(resolve_language(language)).as_ref(),
            |labels, part| labels.get(part),
        )
        .and_then(Value::as_str)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_saved_language_gives_english() {
        for tag in ["", "system", "en-GB", "de-DE", "C"] {
            assert_eq!(resolve_language(tag), "en-US");
        }
        assert!(!supported("es-MX"));
        assert!(supported("system"));
        for &tag in LANGUAGES {
            assert!(supported(tag));
            assert_eq!(resolve_language(tag), tag);
            assert!(Arc::ptr_eq(&labels(tag), &labels(tag)));
            assert!(!label(tag, "settings.title").is_empty());
        }
    }
}
