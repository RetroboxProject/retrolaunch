//! The system's keyboard layout, as `retrobox-system-settings keyboard …` reports
//! and sets it (Retrobox's own program; it writes `/etc/default/keyboard`, which
//! the session reads when it starts). Pure parsing here; the app runs the program.

/// What the program knows about the keyboard.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layouts {
    /// XKB layout codes with their names, as `list-layouts` prints them.
    pub layouts: Vec<(String, String)>,
    /// Layout in use, and its variant (empty: none).
    pub layout: String,
    pub variant: String,
}

/// `code name…` lines into `(code, name)` pairs.
pub fn parse_pairs(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            let (code, name) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
            (!code.is_empty()).then(|| (code.to_string(), name.trim().to_string()))
        })
        .collect()
}

/// The output of `keyboard get`: `layout variant`, the variant being `none` when there is none.
pub fn parse_current(text: &str) -> (String, String) {
    let mut words = text.split_whitespace();
    let layout = words.next().unwrap_or_default().to_string();
    let variant = words.next().filter(|v| *v != "none").unwrap_or_default().to_string();
    (layout, variant)
}

/// Label of a layout in a list.
pub fn label((code, name): &(String, String)) -> String {
    if name.is_empty() {
        code.clone()
    } else {
        format!("{name} ({code})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_what_the_program_prints() {
        let pairs = parse_pairs("es Spanish\nal Albanian\n\ncustom A user-defined custom Layout\n");
        assert_eq!(pairs[0], ("es".to_string(), "Spanish".to_string()));
        assert_eq!(pairs[2].1, "A user-defined custom Layout");
        assert_eq!(parse_current("es none\n"), ("es".to_string(), String::new()));
        assert_eq!(parse_current("us dvorak"), ("us".to_string(), "dvorak".to_string()));
        assert_eq!(label(&pairs[0]), "Spanish (es)");
    }
}
