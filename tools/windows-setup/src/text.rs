//! Words on the screen.
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Text {
    pub welcome: String,
    pub welcome_sub: String,
    pub back: String,
    pub back_sub: String,
    pub install: String,
    pub update: String,
    pub options: String,
    pub location: String,
    pub change: String,
    pub thumbnails: String,
    pub thumbnails_hint: String,
    pub choose_default: String,
    pub choose_icons: String,
    pub choose_desktop: String,
    pub ready: String,
    /// Shown one after another. The last one waits for the end.
    pub lines: Vec<String>,
    pub done: String,
    pub done_sub: String,
    pub done_default: String,
    pub watch: String,
    pub default_player: String,
    pub failed: String,
    pub failed_sub: String,
    pub retry: String,
    /// `{name}` is the developer.
    pub credit: String,
    pub credit_more: String,
}

const SOURCE: &str = include_str!("../text/en-US.json");

pub fn load() -> Text {
    let mut text: Text = serde_json::from_str(SOURCE).expect("checked by a test");
    text.credit = text.credit.replace("{name}", "Jagesh Pandey");
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_is_complete() {
        let text = load();
        assert_eq!(text.lines.len(), 8);
        assert!(text.credit.contains("Jagesh Pandey"));
        let raw: serde_json::Map<String, serde_json::Value> = serde_json::from_str(SOURCE).unwrap();
        assert!(raw.values().all(|v| v != ""));
    }
}
