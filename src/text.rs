//! Fills the host's text with the names System Settings shows.
//!
//! The host writes the tray's text in its own language and refers to a
//! control in System Settings by the key System Settings uses for it, such as
//! `Click “{ACCESSIBILITY_ADD_BYPASS}”.` The guide replaces each key with the
//! label in the language System Settings runs in, so the tray names exactly
//! what the user sees there, even when the two apps use different languages.

use std::collections::HashMap;

/// Labels from System Settings' Privacy & Security extension on macOS 27.3,
/// in English. They stand in when a label cannot be read at run time.
pub const ENGLISH_LABELS: &[(&str, &str)] = &[
    ("ACCESSIBILITY", "System & App Protection Override"),
    ("ACCESSIBILITY_ADD_BYPASS", "Override System Protections"),
    ("ACCESSIBILITY_ADD_CHOOSE_APPS", "Choose Apps"),
    ("ACCESSIBILITY_ADD_MENU_CHOOSE_APP", "Choose App…"),
    (
        "ACCESSIBILITY_ADD_MENU_RECENTLY_REQUESTED",
        "Recently Requested",
    ),
    (
        "ACCESSIBILITY_BYPASS_ALLOW",
        "Allow System & App Protection Override",
    ),
    ("ACCESSIBILITY_DESTINATION_ALLOWED", "Always"),
    ("ACCESSIBILITY_DESTINATION_ASK", "Ask First"),
    ("ALL_FILES", "Full Disk Access"),
    ("BYPASS_APPROVAL_OK", "OK"),
    ("FDA_ASK_BYPASS", "Bypass System Protections"),
    ("FDA_ASK_CHOOSE_FOLDERS", "Choose Folders"),
    ("FDA_REVIEW_ALLOW", "Turn On Full Disk Access"),
    ("SCREENANDAUDIOCAPTURE", "Screen & System Audio Recording"),
];

/// System Settings' labels by key, with the English labels behind them.
#[derive(Debug, Clone, Default)]
pub struct Labels {
    localized: HashMap<String, String>,
}

/// A piece of filled text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Span {
    pub text: String,
    /// The text is one of System Settings' labels.
    pub label: bool,
}

fn push_plain(spans: &mut Vec<Span>, plain: &mut String) {
    if !plain.is_empty() {
        spans.push(Span {
            text: std::mem::take(plain),
            label: false,
        });
    }
}

impl Labels {
    pub fn new(localized: HashMap<String, String>) -> Self {
        Self { localized }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.localized.get(key).map(String::as_str).or_else(|| {
            ENGLISH_LABELS
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| *v)
        })
    }

    /// Replaces each `{KEY}` in `template` with its label. A key made of
    /// uppercase letters, digits and underscores that has no label stays as
    /// written, so a missing label is visible instead of silently dropped.
    pub fn fill(&self, template: &str) -> String {
        self.spans(template)
            .into_iter()
            .map(|span| span.text)
            .collect()
    }

    /// Like [`Labels::fill`], but keeps each label apart from the host's text,
    /// so the tray can show System Settings' words in bold.
    pub(crate) fn spans(&self, template: &str) -> Vec<Span> {
        let mut spans = Vec::new();
        let mut plain = String::new();
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            plain.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            match after.find('}') {
                Some(end) if is_key(&after[..end]) => {
                    match self.get(&after[..end]) {
                        Some(label) => {
                            push_plain(&mut spans, &mut plain);
                            spans.push(Span {
                                text: label.to_string(),
                                label: true,
                            });
                        }
                        None => plain.push_str(&rest[start..start + end + 2]),
                    }
                    rest = &after[end + 1..];
                }
                _ => {
                    plain.push('{');
                    rest = after;
                }
            }
        }
        plain.push_str(rest);
        push_plain(&mut spans, &mut plain);
        spans
    }
}

/// Quotation marks that open and close a label in the host's languages.
const QUOTES: &[(char, char)] = &[
    ('“', '”'),
    ('„', '“'),
    ('‘', '’'),
    ('「', '」'),
    ('『', '』'),
    ('«', '»'),
    ('"', '"'),
];

/// Removes the quotation marks around each label, for text that sets labels
/// apart some other way, such as in bold. A mark goes only when both sides of
/// a pair are there.
pub(crate) fn unquote(mut spans: Vec<Span>) -> Vec<Span> {
    for i in 1..spans.len().saturating_sub(1) {
        if !spans[i].label || spans[i - 1].label || spans[i + 1].label {
            continue;
        }
        let (Some(open), Some(close)) = (
            spans[i - 1].text.chars().last(),
            spans[i + 1].text.chars().next(),
        ) else {
            continue;
        };
        if QUOTES.contains(&(open, close)) {
            spans[i - 1].text.pop();
            spans[i + 1].text.drain(..close.len_utf8());
        }
    }
    spans.retain(|span| !span.text.is_empty());
    spans
}

fn is_key(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unquote_drops_only_matched_pairs() {
        let labels = Labels::new(HashMap::new());
        let texts =
            |spans: Vec<Span>| -> Vec<String> { spans.into_iter().map(|span| span.text).collect() };
        assert_eq!(
            texts(unquote(labels.spans(
                "Click “{ACCESSIBILITY_ADD_BYPASS}”, or „{BYPASS_APPROVAL_OK}“."
            ))),
            ["Click ", "Override System Protections", ", or ", "OK", "."]
        );
        assert_eq!(
            texts(unquote(labels.spans("「{BYPASS_APPROVAL_OK}」をクリック"))),
            ["OK", "をクリック"]
        );
        // An unmatched mark stays.
        assert_eq!(
            texts(unquote(labels.spans("Click “{BYPASS_APPROVAL_OK} now"))),
            ["Click “", "OK", " now"]
        );
    }

    #[test]
    fn spans_keep_labels_apart() {
        let labels = Labels::new(HashMap::from([(
            "ACCESSIBILITY_ADD_BYPASS".to_string(),
            "覆盖系统保护".to_string(),
        )]));
        let plain = |text: &str| Span {
            text: text.to_string(),
            label: false,
        };
        assert_eq!(
            labels.spans("点按“{ACCESSIBILITY_ADD_BYPASS}”。{MISSING}"),
            vec![
                plain("点按“"),
                Span {
                    text: "覆盖系统保护".to_string(),
                    label: true,
                },
                plain("”。{MISSING}"),
            ]
        );
    }

    fn labels(pairs: &[(&str, &str)]) -> Labels {
        Labels::new(
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    #[test]
    fn fills_keys_with_localized_labels() {
        let labels = labels(&[("ACCESSIBILITY_ADD_BYPASS", "覆盖系统保护")]);
        assert_eq!(
            labels.fill("点按“{ACCESSIBILITY_ADD_BYPASS}”。"),
            "点按“覆盖系统保护”。"
        );
    }

    #[test]
    fn falls_back_to_english() {
        let labels = Labels::default();
        assert_eq!(
            labels.fill("Choose it under “{ACCESSIBILITY_ADD_MENU_RECENTLY_REQUESTED}”."),
            "Choose it under “Recently Requested”."
        );
    }

    #[test]
    fn leaves_unknown_keys_and_other_braces_alone() {
        let labels = Labels::default();
        assert_eq!(labels.fill("{NOT_A_LABEL} {x} {"), "{NOT_A_LABEL} {x} {");
        assert_eq!(labels.fill("{}{OK"), "{}{OK");
    }

    #[test]
    fn fills_several_keys() {
        let labels = Labels::default();
        assert_eq!(
            labels.fill("{BYPASS_APPROVAL_OK}, {BYPASS_APPROVAL_OK}"),
            "OK, OK"
        );
    }
}
