//! Undo and redo for a TextInput. Each step is the value and selection
//! from before it, so an undo restores exactly what the user had. Typing
//! and deleting runs merge into one step each; a caret move, a paste, a cut
//! or a change of kind starts another. A value JavaScript sets clears it.

use std::collections::VecDeque;

use super::text_edit::InputState;

/// Steps kept for undo; the oldest is dropped beyond this.
const MAX_STEPS: usize = 100;

/// The value and selection a step restores.
#[derive(Clone)]
pub(super) struct Snapshot {
    raw: String,
    caret: usize,
    anchor: Option<usize>,
}

/// What an edit did, for merging: typed characters and deletions join runs,
/// anything else is a step of its own.
#[derive(Clone, Copy)]
pub(super) enum Change {
    Type(char),
    Delete,
    Other,
}

/// The kind of run an edit belongs to.
#[derive(Clone, Copy, PartialEq)]
enum Run {
    Typing,
    Deleting,
}

#[derive(Clone, Default)]
pub(super) struct History {
    /// Steps to undo, the newest last.
    undo: VecDeque<Snapshot>,
    /// Steps undone, the newest last. Any new edit clears them.
    redo: Vec<Snapshot>,
    /// The run the last edit was in; the next edit may join it.
    run: Option<Run>,
}

impl History {
    /// Whether an edit starts a new step rather than joining the run before
    /// it, and records the edit's run. `prev` is the character before where
    /// the edit lands.
    pub(super) fn starts_step(&mut self, change: Change, prev: Option<char>) -> bool {
        let joins = match (self.run, change) {
            // A space after a word starts the next word's step.
            (Some(Run::Typing), Change::Type(c)) => {
                !(c.is_whitespace() && prev.is_some_and(|p| !p.is_whitespace()))
            }
            (Some(Run::Deleting), Change::Delete) => true,
            _ => false,
        };
        self.run = match change {
            Change::Type(_) => Some(Run::Typing),
            Change::Delete => Some(Run::Deleting),
            Change::Other => None,
        };
        !joins
    }

    /// Keeps the state before a step. A new edit makes the undone steps
    /// unreachable, so they go.
    pub(super) fn push(&mut self, before: Snapshot) {
        self.redo.clear();
        self.push_undo(before);
    }

    /// The next edit starts a new step, as after a caret move.
    pub(super) fn break_run(&mut self) {
        self.run = None;
    }

    /// Takes the newest step back, keeping `now` for redo.
    pub(super) fn undo(&mut self, now: Snapshot) -> Option<Snapshot> {
        let before = self.undo.pop_back()?;
        self.redo.push(now);
        self.break_run();
        Some(before)
    }

    /// Takes the newest undone step again, keeping `now` for undo.
    pub(super) fn redo(&mut self, now: Snapshot) -> Option<Snapshot> {
        let after = self.redo.pop()?;
        self.push_undo(now);
        self.break_run();
        Some(after)
    }

    /// Forgets everything: the value was replaced by JavaScript.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    fn push_undo(&mut self, step: Snapshot) {
        self.undo.push_back(step);
        if self.undo.len() > MAX_STEPS {
            self.undo.pop_front();
        }
    }
}

impl InputState {
    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot {
            raw: self.raw.clone(),
            caret: self.caret,
            anchor: self.anchor,
        }
    }

    pub(super) fn restore(&mut self, step: Snapshot) {
        self.raw = step.raw;
        self.caret = step.caret;
        self.anchor = step.anchor;
    }
}
