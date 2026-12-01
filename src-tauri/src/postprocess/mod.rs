use crate::domain::{Mode, ReplacementRule, VocabularyEntry};

/// Composed system & user messages for Stage 2 LLM post-processing (expanded in Wave 4).
#[derive(Debug, Clone)]
pub struct ComposedPrompt {
    pub system_prompt: String,
    pub user_prompt: String,
}

#[derive(Debug, Clone, Default)]
pub struct PromptContext {
    pub active_app_name: Option<String>,
    pub active_window_title: Option<String>,
    pub selected_text: Option<String>,
}

pub fn compose_prompt(
    mode: &Mode,
    raw_transcript: &str,
    vocabulary: &[VocabularyEntry],
    ctx: &PromptContext,
) -> ComposedPrompt {
    let mut system = String::from(
        "You are a voice dictation post-processor. Return ONLY the final text to paste into the user's application — no preamble, no explanations, no surrounding quotes.\n\n",
    );
    system.push_str(&mode.system_prompt);

    if !vocabulary.is_empty() {
        let terms: Vec<&str> = vocabulary.iter().map(|v| v.term.as_str()).collect();
        system.push_str("\n\nPreferred vocabulary spellings: ");
        system.push_str(&terms.join(", "));
    }

    if mode.context.use_active_app {
        if let Some(app_name) = &ctx.active_app_name {
            system.push_str("\n\nActive application: ");
            system.push_str(app_name);
            if let Some(title) = &ctx.active_window_title {
                system.push_str(" (");
                system.push_str(title);
                system.push(')');
            }
        }
    }

    let user_prompt = if mode.context.use_selected_text {
        if let Some(selected) = &ctx.selected_text {
            format!(
                "<selected_text>\n{selected}\n</selected_text>\n\n<spoken_transcript>\n{raw_transcript}\n</spoken_transcript>"
            )
        } else {
            format!("<spoken_transcript>\n{raw_transcript}\n</spoken_transcript>")
        }
    } else {
        format!("<spoken_transcript>\n{raw_transcript}\n</spoken_transcript>")
    };

    ComposedPrompt {
        system_prompt: system,
        user_prompt,
    }
}

/// Deterministic post-processing replacements (literal & regex implemented in Wave 4).
pub fn apply_replacements(input: &str, rules: &[ReplacementRule]) -> String {
    let mut output = input.to_string();
    for rule in rules.iter().filter(|r| r.enabled && !r.is_regex) {
        if rule.case_sensitive {
            output = output.replace(&rule.pattern, &rule.replacement);
        }
    }
    output
}
