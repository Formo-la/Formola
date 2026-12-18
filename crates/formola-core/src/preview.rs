//! Local, read-only transfer previews. No clipboard or model access. Only
//! explicitly selected text is included. The person must review that text
//! for sensitive content before copying to a shared clipboard.
use super::*;

/// ForAI adds the displayed branch, PR summaries and recent change names.
#[derive(Clone, Copy)]
pub enum CopyMode {
    Markdown,
    ForAi { history_limit: u8 },
}

pub struct CopyPreview {
    pub text: String,
    pub provisional: bool,
    pub history_truncated: bool,
}

fn literal(out: &mut String, value: &str) {
    for c in value.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
}

fn line(out: &mut String, field: &Value) -> Result<()> {
    literal(out, field.as_str().ok_or(INVALID)?);
    out.push('\n');
    Ok(())
}

fn provisional(preview: &mut CopyPreview, row: &Record, fields: &[&str]) {
    if fields.iter().any(|key| row.disputed(key)) {
        preview.provisional = true;
        preview.text.push_str("[provisional] ");
    }
}

impl State {
    /// Build the exact text to review from a single selected local view.
    /// A child edit changes the view even when the parent revision stays put.
    /// Reject a changed selection or oversized output before exposing text.
    pub fn copy_preview(
        &self,
        context: &Context,
        issue: &IssueId,
        expected: &Revision,
        view_sequence: u64,
        mode: CopyMode,
    ) -> Result<CopyPreview> {
        self.authorize(context)?;
        if context.source != "person" {
            return Err(DENIED);
        }
        let r = self
            .issues
            .get(issue.as_str())
            .filter(|r| r.live())
            .ok_or(ABSENT)?;
        if self.head != view_sequence || r.revision != expected.as_str() {
            return Err(STALE);
        }
        let mut result = CopyPreview {
            text: String::from("# "),
            provisional: false,
            history_truncated: false,
        };
        provisional(&mut result, r, &["title", "life"]);
        line(&mut result.text, r.value("title"))?;
        result.text.push('\n');
        provisional(&mut result, r, &["body"]);
        line(&mut result.text, r.value("body"))?;
        let children = self.children(r);
        if !children.is_empty() {
            result.text.push_str("\n## Plan\n");
        }
        for child in children {
            result.text.push_str("- ");
            provisional(
                &mut result,
                child,
                &["title", "life", "placement", "status"],
            );
            result.text.push_str(&child.key);
            result.text.push(' ');
            result
                .text
                .push_str(child.value("status").as_str().ok_or(INVALID)?);
            result.text.push(' ');
            line(&mut result.text, child.value("title"))?;
            if result.text.len() > 256 * 1024 {
                return Err(LIMIT);
            }
        }
        if let CopyMode::ForAi { history_limit } = mode {
            check((1..=100).contains(&history_limit))?;
            let github = r.value("github");
            if !github.is_null() {
                result.text.push_str("\n## Branch\n");
                provisional(&mut result, r, &["github"]);
                line(&mut result.text, &github["branch"])?;
                for pr in github["pullRequests"].as_array().ok_or(INVALID)? {
                    result.text.push_str("- PR ");
                    result.text.push_str(text(pr, "number")?);
                    result.text.push(' ');
                    line(&mut result.text, &pr["state"])?;
                }
            }
            result.text.push_str("\n## Recent changes\n");
            let history = self.history.iter().rev().filter(|h| h["issue"] == r.id);
            for (index, event) in history.enumerate() {
                if index == usize::from(history_limit) {
                    result.history_truncated = true;
                    result.text.push_str("Earlier changes omitted.\n");
                    break;
                }
                result.text.push_str("- ");
                result.text.push_str(text(event, "sequence")?);
                result.text.push('.');
                result.text.push_str(text(event, "ordinal")?);
                for field in event["changed"].as_array().ok_or(INVALID)? {
                    let name = field.as_str().ok_or(INVALID)?;
                    result.text.push(' ');
                    result.text.push_str(if name.starts_with("plusOne:") {
                        "reaction"
                    } else {
                        name
                    });
                }
                result.text.push('\n');
            }
        }
        if result.text.len() > 256 * 1024 {
            return Err(LIMIT);
        }
        Ok(result)
    }
}
