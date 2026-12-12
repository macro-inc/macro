//! Whose authority a system wake the owner's own action caused runs with.
//!
//! Some system events follow from the owner's own action: connecting an app
//! from an agent's connect card (`app.connected`), deciding a draft review on
//! its card (`review.decided`, and the `review.settled` of what it started),
//! or an import plan of the owner's workspace finishing for a review of
//! theirs (`import.planned`, which planning produces, not a click; it cannot
//! approve anything). A wake made only of such events acts for the owner, as
//! a program does (their access, never their word), when each card, draft or
//! plan it answers was raised by a turn that acted for the owner, with
//! nothing but such turns since. A turn acted for the owner when it was
//! prompted for them (by them, or by a program running for them), or when it
//! was itself such a wake that met this rule. Other owner-caused system turns
//! are transparent: they neither raise anything nor break the chain. Anything
//! else (another person's or a bot's turn, any other system turn) breaks it,
//! and a wake whose subject was raised before the break acts for nobody, so
//! the owner's action never vouches for what someone else asked.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;

use agent_runtime_protocol_core::action::AgentActionId;
use agent_runtime_protocol_core::notification::{
    Notification, NotificationEvent, ReviewSettlement,
};
use agent_session_core::action_history::RecordedTurn;
use agent_session_core::error::AgentSessionError;
use agent_session_core::model::AgentSessionId;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;

#[cfg(test)]
mod test;

/// Where a review that system events describe came from, and who acted on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewOrigin {
    /// The turn that was running when the review was created; `None` when
    /// none was (or the review predates recording it), which traces to no
    /// turn.
    pub raised_in: Option<AgentActionId>,
    /// Who made the review's current decision, if anyone has.
    pub decided_by: Option<String>,
    /// The account whose apps the review's drafts or plan use.
    pub acting_user: MacroUserIdStr<'static>,
}

/// A boxed [`ReviewOrigins`] read.
pub type ReviewOriginFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<ReviewOrigin>, AgentSessionError>> + Send + 'a>>;

/// Reads where a session's reviews came from. Object safe, so the harness
/// can hold it without another type parameter.
pub trait ReviewOrigins: Send + Sync + 'static {
    /// The origin of `review` in `session`; `None` when there is no such
    /// review in that session.
    fn review_origin(&self, session: AgentSessionId, review: Uuid) -> ReviewOriginFuture<'_>;
}

/// Whether a wake's events are all of kinds the owner's own action can
/// cause, so its turn may act for the owner once [`wake_authority`] agrees.
/// Every kind is listed so a new one must decide.
#[must_use]
pub fn may_act_for_owner(notifications: &[Notification]) -> bool {
    !notifications.is_empty()
        && notifications
            .iter()
            .all(|notification| match notification.event {
                NotificationEvent::AppConnected { .. }
                | NotificationEvent::ReviewDecided { .. }
                | NotificationEvent::ReviewSettled { .. }
                | NotificationEvent::ImportPlanned { .. }
                | NotificationEvent::SubagentFinished { .. } => true,
            })
}

/// The reviews events describe, whose origins [`wake_authority`] reads.
pub fn reviews_described(notifications: &[Notification]) -> impl Iterator<Item = Uuid> + '_ {
    notifications
        .iter()
        .filter_map(|notification| notification.event.review())
}

/// What an owner-caused event answers: the card, review, or subagent run that asked.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Subject {
    /// An agent's connect card, by app slug.
    ConnectCard(String),
    /// A draft or import review, by id.
    Review(Uuid),
    /// A background subagent run delegated by this session, by run id.
    Subagent(Uuid),
}

/// What `notification` answers, when the owner's own action caused it;
/// `None` for anything else.
fn owner_caused(
    notification: &Notification,
    owner: &MacroUserIdStr<'static>,
    origins: &HashMap<Uuid, ReviewOrigin>,
) -> Option<Subject> {
    match &notification.event {
        // Produced only once the session's owner reported the connection.
        // Its slug read as the integration, like the cards it answers
        // (`connect_buttons`), so a legacy product id on either side meets.
        NotificationEvent::AppConnected { app_slug, .. } => Some(Subject::ConnectCard(
            integrations_core::models::integration_slug(app_slug).to_owned(),
        )),
        // The authenticated decider is in the event itself.
        NotificationEvent::ReviewDecided { review, outcome }
        | NotificationEvent::ReviewSettled {
            review,
            settlement: ReviewSettlement::Actions(outcome),
        } => (outcome.by == owner.as_ref()).then_some(Subject::Review(*review)),
        // An import's settlement names nobody: its review's decision does.
        NotificationEvent::ReviewSettled {
            review,
            settlement: ReviewSettlement::Import { .. },
        } => (origins.get(review)?.decided_by.as_deref() == Some(owner.as_ref()))
            .then_some(Subject::Review(*review)),
        // A plan the owner's review asked for, of the owner's own workspace.
        NotificationEvent::ImportPlanned { review, .. } => {
            (origins.get(review)?.acting_user == *owner).then_some(Subject::Review(*review))
        }
        // Produced internally by SubagentRunService when a child run of this
        // owner's session finishes.
        NotificationEvent::SubagentFinished { run_id, .. } => Some(Subject::Subagent(*run_id)),
    }
}

/// Every event's subject when all of them are owner-caused; `None` if any
/// is not, or there are none.
fn owner_caused_all(
    notifications: &[Notification],
    owner: &MacroUserIdStr<'static>,
    origins: &HashMap<Uuid, ReviewOrigin>,
) -> Option<Vec<Subject>> {
    if notifications.is_empty() {
        return None;
    }
    notifications
        .iter()
        .map(|notification| owner_caused(notification, owner, origins))
        .collect()
}

/// How [`wake_authority`] decided, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Authority {
    /// The wake acts for the owner.
    pub for_owner: bool,
    /// Why, as a stable word for searching logs.
    pub reason: &'static str,
    /// System turns passed over as owner-caused but not acting for them.
    pub passed_over: usize,
}

/// Whether a wake made of `wake`'s events acts for `owner`.
///
/// `turns` are the session's turns oldest first, ending with its latest;
/// `latest_for_owner` says whether the latest turn's recorded prompter acted
/// for the owner, which outranks the log's actor for a prompt. `origins`
/// holds the reviews the events in `turns` and `wake` describe.
#[must_use]
pub fn wake_authority(
    turns: &[RecordedTurn],
    latest_for_owner: bool,
    wake: &[Notification],
    owner: &MacroUserIdStr<'static>,
    origins: &HashMap<Uuid, ReviewOrigin>,
) -> Authority {
    let decided = |for_owner, reason, passed_over| Authority {
        for_owner,
        reason,
        passed_over,
    };
    let Some(wanted) = owner_caused_all(wake, owner, origins) else {
        return decided(false, "not_owner_caused", 0);
    };
    // What turns acting for the owner raised since the chain last broke.
    let mut raised: HashSet<Subject> = HashSet::new();
    let mut ever_raised: HashSet<Subject> = HashSet::new();
    let mut has_owner_turn = false;
    let mut ever_had_owner_turn = false;
    let mut broken_by = None;
    let mut passed_over = 0;
    let subjects_authorized =
        |subjects: &[Subject], raised: &HashSet<Subject>, owner_turn: bool| {
            subjects.iter().all(|subject| match subject {
                Subject::Subagent(_) => owner_turn,
                other => raised.contains(other),
            })
        };
    for (index, turn) in turns.iter().enumerate() {
        let acted_for_owner = if turn.system {
            match owner_caused_all(&turn.notifications, owner, origins) {
                Some(subjects) if subjects_authorized(&subjects, &raised, has_owner_turn) => true,
                Some(_) => {
                    passed_over += 1;
                    continue;
                }
                None => false,
            }
        } else if index + 1 == turns.len() {
            latest_for_owner
        } else {
            turn.actor.as_ref() == Some(owner)
        };
        if !acted_for_owner {
            raised.clear();
            has_owner_turn = false;
            broken_by = Some(if turn.system {
                "system_turn"
            } else {
                "other_prompter"
            });
            continue;
        }
        has_owner_turn = true;
        ever_had_owner_turn = true;
        let cards = turn
            .last_text
            .as_deref()
            .map(crate::app_connections::connect_buttons)
            .unwrap_or_default()
            .into_iter()
            .map(Subject::ConnectCard);
        let reviews = origins
            .iter()
            .filter(|(_, origin)| origin.raised_in == Some(turn.action))
            .map(|(id, _)| Subject::Review(*id));
        for subject in cards.chain(reviews) {
            ever_raised.insert(subject.clone());
            raised.insert(subject);
        }
    }
    if subjects_authorized(&wanted, &raised, has_owner_turn) {
        return decided(true, "raised_by_owner", passed_over);
    }
    let reason = match broken_by {
        Some(reason) if subjects_authorized(&wanted, &ever_raised, ever_had_owner_turn) => reason,
        _ => "not_raised_by_owner",
    };
    decided(false, reason, passed_over)
}
