//! A suggestion's lifecycle: which [`SuggestionState`] each thing done to a
//! suggestion moves it from, and to.
//!
//! [`transition`] is the whole table. The service derives the states each
//! write may start from with [`sources`], and the repository's SQL guards are
//! tested against the table, so the two never drift.
//!
//! | Event | From | To |
//! | --- | --- | --- |
//! | `take_on` | proposed | accepted |
//! | `start_run` | proposed, accepted | accepted |
//! | `complete` | proposed, accepted | done |
//! | `answer` | proposed, accepted | done |
//! | `run_finished` | accepted | done |
//! | `dismiss` | proposed, accepted | dismissed |
//! | `retire` | proposed, accepted | retired |
//! | `resolve` | proposed, accepted | resolved |
//! | `rewrite`, `attach_draft` | proposed, accepted | the same |
//! | `restore` | done, dismissed, resolved, retired | proposed |
//! | `undo` | dismissed, done | proposed |
//!
//! Rules beyond the states sit with the service: a dismissed suggestion comes
//! back only with a reason, or undone by the person within five minutes; the
//! person undoes being done only on a suggestion they completed themself (not
//! a finished run or an answered reply), within five minutes too; a background prompt suggestion starts a run only while none is unsettled;
//! opening a reply suggestion only takes it on, and the person's own reply on
//! its item answers it (through resolution); and taking on an accepted
//! suggestion or completing a done one changes nothing.
//!
//! A routine suggestion doesn't follow this table: it moves only with its
//! routine suggestion, as `RoutineSuggestionState::card` in
//! `crates/ai/routines/scheduled_action` says, through
//! `suggestions_db_utils::move_routine_card`. That also moves a retired one
//! to dismissed, and a dismissed or retired one to done when the person saves
//! its routine. Here it is never accepted, restored or undone.

use strum::IntoEnumIterator;

use super::model::SuggestionState;

#[cfg(test)]
mod test;

/// Something done to a suggestion that may move its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr, strum::EnumIter)]
#[strum(serialize_all = "snake_case")]
pub enum LifecycleEvent {
    /// It is taken on without being done yet: a background prompt suggestion
    /// by someone acting for the person, for the person to run, or a reply
    /// suggestion opened (its item or its draft) before it is answered.
    TakeOn,
    /// The person runs a background prompt suggestion.
    StartRun,
    /// The person acts on a suggestion that opening does: one that doesn't
    /// run and doesn't wait for a reply.
    Complete,
    /// The person answered a reply suggestion's item themself: done, as it
    /// asked.
    Answer,
    /// Its background run finished.
    RunFinished,
    /// The person isn't interested.
    Dismiss,
    /// A generation session found it no longer matters.
    Retire,
    /// An event ended it, such as its email being answered.
    Resolve,
    /// A generation session changes its words, or suggests it again.
    Rewrite,
    /// A generation session attaches a reply draft.
    AttachDraft,
    /// A generation session suggests a closed suggestion again.
    Restore,
    /// The person takes back their dismissal, or their marking it done,
    /// within minutes of it.
    Undo,
}

/// The state `event` moves a suggestion in state `from` to, or `None` when
/// it doesn't apply there.
pub fn transition(from: SuggestionState, event: LifecycleEvent) -> Option<SuggestionState> {
    use LifecycleEvent as E;
    use SuggestionState as S;
    match (event, from) {
        (E::TakeOn, S::Proposed) => Some(S::Accepted),
        (E::StartRun, S::Proposed | S::Accepted) => Some(S::Accepted),
        (E::Complete | E::Answer, S::Proposed | S::Accepted) => Some(S::Done),
        (E::RunFinished, S::Accepted) => Some(S::Done),
        (E::Dismiss, S::Proposed | S::Accepted) => Some(S::Dismissed),
        (E::Retire, S::Proposed | S::Accepted) => Some(S::Retired),
        (E::Resolve, S::Proposed | S::Accepted) => Some(S::Resolved),
        (E::Rewrite | E::AttachDraft, S::Proposed | S::Accepted) => Some(from),
        (E::Restore, S::Done | S::Dismissed | S::Resolved | S::Retired) => Some(S::Proposed),
        (E::Undo, S::Dismissed | S::Done) => Some(S::Proposed),
        (
            E::TakeOn
            | E::StartRun
            | E::Complete
            | E::Answer
            | E::RunFinished
            | E::Dismiss
            | E::Retire
            | E::Resolve
            | E::Rewrite
            | E::AttachDraft
            | E::Restore
            | E::Undo,
            _,
        ) => None,
    }
}

/// Every state `event` applies in.
pub fn sources(event: LifecycleEvent) -> Vec<SuggestionState> {
    SuggestionState::iter()
        .filter(|state| transition(*state, event).is_some())
        .collect()
}

/// Whether moving a suggestion to `to` cancels its unsettled run: it closed
/// without being done (dismissed, resolved or retired).
pub fn cancels_run(to: SuggestionState) -> bool {
    !to.is_open() && to != SuggestionState::Done
}
