use regex::{Regex, RegexBuilder};

use crate::{
    domain::ReplacementRule,
    error::{EarError, EarResult},
};

pub fn apply_replacements(input: &str, rules: &[ReplacementRule]) -> EarResult<String> {
    let mut output = input.to_string();
    for rule in rules.iter().filter(|rule| rule.enabled) {
        if rule.pattern.is_empty() {
            continue;
        }
        let regex = if rule.is_regex {
            RegexBuilder::new(&rule.pattern)
                .case_insensitive(!rule.case_sensitive)
                .build()
        } else {
            RegexBuilder::new(&regex::escape(&rule.pattern))
                .case_insensitive(!rule.case_sensitive)
                .build()
        }
        .map_err(|error| {
            EarError::Config(format!("invalid replacement regex '{}': {error}", rule.id))
        })?;
        output = replace_rule(&output, &regex, rule);
    }
    Ok(output)
}

fn replace_rule(input: &str, regex: &Regex, rule: &ReplacementRule) -> String {
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0_usize;
    for captures in regex.captures_iter(input) {
        let Some(matched) = captures.get(0) else {
            continue;
        };
        if rule.whole_word && !has_word_boundaries(input, matched.start(), matched.end()) {
            continue;
        }
        output.push_str(&input[cursor..matched.start()]);
        if rule.is_regex {
            let mut replacement = String::new();
            captures.expand(&rule.replacement, &mut replacement);
            output.push_str(&replacement);
        } else {
            output.push_str(&rule.replacement);
        }
        cursor = matched.end();
    }
    output.push_str(&input[cursor..]);
    output
}

fn has_word_boundaries(input: &str, start: usize, end: usize) -> bool {
    let previous = input[..start].chars().next_back();
    let next = input[end..].chars().next();
    !previous.is_some_and(is_word_character) && !next.is_some_and(is_word_character)
}

fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(pattern: &str, replacement: &str) -> ReplacementRule {
        ReplacementRule {
            id: "rule".to_string(),
            pattern: pattern.to_string(),
            replacement: replacement.to_string(),
            is_regex: false,
            case_sensitive: false,
            whole_word: false,
            enabled: true,
        }
    }

    #[test]
    fn ordered_case_insensitive_literal_replacements_apply() {
        let mut second = rule("hear", "listen");
        second.case_sensitive = true;
        let output =
            apply_replacements("Ear is EAR", &[rule("ear", "hear"), second]).expect("replacements");
        assert_eq!(output, "listen is listen");
    }

    #[test]
    fn whole_word_literal_does_not_replace_substrings() {
        let mut whole = rule("ear", "hear");
        whole.whole_word = true;
        let output = apply_replacements("Ear hears ear_ear ear!", &[whole]).expect("replacements");
        assert_eq!(output, "hear hears ear_ear hear!");
    }

    #[test]
    fn regex_replacements_support_capture_groups_and_boundaries() {
        let mut regex = rule(r"(\w+)@example\.com", "$1@example.org");
        regex.is_regex = true;
        let output = apply_replacements("dev@example.com", &[regex]).expect("regex");
        assert_eq!(output, "dev@example.org");

        let mut bounded = rule("cat", "dog");
        bounded.is_regex = true;
        bounded.whole_word = true;
        let output = apply_replacements("cat concatenate Cat!", &[bounded]).expect("regex");
        assert_eq!(output, "dog concatenate dog!");
    }

    #[test]
    fn disabled_and_invalid_rules_have_defined_behavior() {
        let mut disabled = rule("ear", "hear");
        disabled.enabled = false;
        assert_eq!(
            apply_replacements("ear", &[disabled]).expect("disabled"),
            "ear"
        );
        let mut invalid = rule("(", "x");
        invalid.is_regex = true;
        assert!(apply_replacements("ear", &[invalid]).is_err());
    }
}
