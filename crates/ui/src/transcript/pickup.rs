// A run the app closed on, picked back up: the message that carries it on, and the line it shows
// as in place of a bubble, since the user never typed it.

use gpui::{AnyElement, Context, div, prelude::*, relative};
use hyprspace_proto::Prompt;

use super::TranscriptView;
use super::render::{fold_head, folding, unfold};
use crate::colors;
use crate::zoom::px;

const HEAD: &str = "HyprSpace closed before your last run finished.";
const UPDATE: &str = " It restarted to install an update.";
// what earlier versions sent, so their journals still read as pick-ups
const BEFORE: [&str; 2] = [
    "The app closed before your last run finished.",
    "HyprSpace restarted to install an update while you were working.",
];
const SHOWN: usize = 10;

impl TranscriptView {
    /// The app quit while this thread ran: once its journal shows the run was cut off, it
    /// carries on, told what background work stopped with it.
    pub fn pick_up(&mut self, updated: bool, work: Vec<String>, cx: &mut Context<Self>) {
        self.pick_up = Some((updated, work));
        self.continue_cut(cx);
    }

    pub(super) fn continue_cut(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.cut.is_none() {
            return;
        }
        if let Some((updated, work)) = self.pick_up.take() {
            let prompt = self.carry_on(updated, &work);
            self.offer(prompt, cx);
        }
    }

    pub(super) fn resume_cut(&mut self, cx: &mut Context<Self>) {
        let prompt = self.carry_on(false, &[]);
        self.offer(prompt, cx);
    }

    // a cut-off run that nothing came back for sends its message again: the journal saves a
    // prompt before the CLI takes it, so the CLI may never have seen it
    fn carry_on(&self, updated: bool, work: &[String]) -> Prompt {
        let unanswered = self.cut.and_then(|cut| self.model.unanswered(cut));
        Prompt {
            text: message(updated, work, unanswered.as_ref().map(|p| p.text.as_str())),
            images: unanswered.map(|p| p.images).unwrap_or_default(),
        }
    }
}

fn message(updated: bool, work: &[String], unanswered: Option<&str>) -> String {
    let mut text = String::from(HEAD);
    if updated {
        text.push_str(UPDATE);
    }
    match unanswered {
        Some(said) => {
            text.push_str(" If you hadn't started on my last message yet, here it is again:\n\n");
            text.push_str(said.trim());
        }
        None => text.push_str(" Continue where you left off."),
    }
    if !work.is_empty() {
        text.push_str(
            "\n\nThis background work stopped with it and will not report back, so start again what you still need:",
        );
        for label in work.iter().take(SHOWN) {
            text.push_str("\n- ");
            text.push_str(label);
        }
        if work.len() > SHOWN {
            text.push_str(&format!("\n- and {} more", work.len() - SHOWN));
        }
    }
    text
}

pub(super) fn is_pick_up(text: &str) -> bool {
    text.starts_with(HEAD) || BEFORE.iter().any(|b| text.starts_with(b))
}

fn label(text: &str) -> &'static str {
    if text.starts_with(&format!("{HEAD}{UPDATE}")) || text.starts_with(BEFORE[1]) {
        "Picked up after HyprSpace updated"
    } else {
        "Picked up after HyprSpace restarted"
    }
}

pub(super) fn row(
    v: &TranscriptView,
    ix: usize,
    text: &str,
    cx: &mut Context<TranscriptView>,
) -> AnyElement {
    let open = v.expanded.contains(&ix);
    let head = fold_head(
        ("pick-up", ix),
        open,
        label(text).into(),
        None,
        cx,
        move |v| {
            if !v.expanded.remove(&ix) {
                v.expanded.insert(ix);
            }
        },
    );
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(head)
        .when(open || folding(cx, ("pick-up", ix)), |d| {
            d.child(unfold(
                cx,
                ("pick-up", ix),
                open,
                div()
                    .pl(px(26.))
                    .text_size(px(12.5))
                    .line_height(relative(1.55))
                    .text_color(colors::text3())
                    .child(text.trim().to_string()),
            ))
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_up_run_hears_what_stopped() {
        assert!(!message(false, &[], None).contains("background"));
        let work: Vec<String> = (1..=12).map(|n| format!("Dev server {n}")).collect();
        let text = message(true, &work, None);
        assert_eq!(label(&text), "Picked up after HyprSpace updated");
        assert!(text.contains("\n- Dev server 1\n"));
        assert!(text.contains("- Dev server 10\n- and 2 more"));
        assert!(!text.contains("Dev server 11"));
    }

    #[test]
    fn a_message_that_never_got_an_answer_goes_again() {
        let text = message(false, &[], Some(" Fix the login page \n"));
        assert!(text.ends_with("here it is again:\n\nFix the login page"));
        assert_eq!(label(&text), "Picked up after HyprSpace restarted");
    }

    #[test]
    fn only_pick_ups_read_as_one() {
        assert!(is_pick_up(&message(false, &[], None)));
        assert!(is_pick_up(
            "The app closed before your last run finished. Continue where you left off."
        ));
        assert_eq!(
            label("HyprSpace restarted to install an update while you were working. Continue."),
            "Picked up after HyprSpace updated"
        );
        assert!(!is_pick_up("HyprSpace closed? Why did it close"));
    }
}
