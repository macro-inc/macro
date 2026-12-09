use chrono::{DateTime, Utc};
use filter_ast::{ExpandFrame, Expr, FoldTree, TryExpandNode};
use model_owner::Owner;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{InitiativeFilters, ast::ExpandErr, ast::properties::WholeDayZone};

/// The possible literal values in an initiative filter AST.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum InitiativeLiteral {
    /// Opt this query into initiatives at all.
    ///
    /// Initiatives are **off by default** — a query that
    /// says nothing about them gets none, so adding them to Soup did not
    /// change what pre-existing Soup views return. Asking for specific ids,
    /// owners or notification states also counts as opting in.
    #[serde(rename = "inc")]
    Include,
    /// Case-insensitive substring of the initiative name.
    NameContains(String),
    /// Inclusive upper due-date bound.
    DueBefore(DueBound),
    /// Inclusive lower due-date bound.
    DueAfter(DueBound),
    /// Filter by initiative id.
    #[serde(rename = "id")]
    Id(Uuid),
    /// Filter by the initiative's owner.
    #[serde(rename = "o")]
    Owner(Owner),
    /// An initiative with a non-deleted notification in this exact state.
    #[serde(rename = "ns")]
    NotificationState(crate::NotificationState),
}

impl ExpandFrame<InitiativeLiteral> for InitiativeFilters {
    type Err = ExpandErr;

    fn expand_ast(
        filter_request: InitiativeFilters,
    ) -> Result<Option<Expr<InitiativeLiteral>>, Self::Err> {
        let InitiativeFilters {
            include,
            initiative_ids,
            owners,
            name,
            due_before,
            due_after,
            notification_filters,
        } = filter_request;

        let include = include.then_some(Expr::val(InitiativeLiteral::Include));

        let notification_state = notification_filters
            .into_unique_states()
            .into_iter()
            .map(|state| Expr::val(InitiativeLiteral::NotificationState(state)))
            .reduce(Expr::or);

        let ids = initiative_ids
            .iter()
            .map(|s| Uuid::parse_str(s))
            .try_expand(|r| r.map(InitiativeLiteral::Id), Expr::or)?;

        let owners = owners
            .iter()
            .map(|owner| Owner::from_principal_str(owner))
            .try_expand(|r| r.map(InitiativeLiteral::Owner), Expr::or)?;

        Ok([
            include,
            ids,
            owners,
            name.map(|v| Expr::val(InitiativeLiteral::NameContains(v))),
            due_before.map(|v| Expr::val(InitiativeLiteral::DueBefore(v.into()))),
            due_after.map(|v| Expr::val(InitiativeLiteral::DueAfter(v.into()))),
            notification_state,
        ]
        .into_iter()
        .fold_with(Expr::and))
    }
}

/// A due-date bound: an instant, compared with the due date as
/// `DateRange` compares a property date.
///
/// Serializes as the bare instant: the zone is the viewer's, set from the
/// request on every page, never written in a filter or carried by a cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DueBound {
    /// The bound's instant.
    pub at: DateTime<Utc>,
    /// The viewer's time zone. A due date without a time stored at 00:00 UTC
    /// is that calendar day, so it compares as the day's midnight in this
    /// zone; every other value, and every value when this is absent,
    /// compares by its instant.
    #[serde(skip)]
    pub whole_days_in: Option<WholeDayZone>,
}

impl From<DateTime<Utc>> for DueBound {
    fn from(at: DateTime<Utc>) -> Self {
        Self {
            at,
            whole_days_in: None,
        }
    }
}

impl InitiativeLiteral {
    /// Compare due-date bounds in `zone`, or by instant without one; other
    /// literals are unchanged.
    pub fn with_whole_days_in(self, zone: Option<&WholeDayZone>) -> Self {
        let bound = |bound: DueBound| DueBound {
            whole_days_in: zone.cloned(),
            ..bound
        };
        match self {
            Self::DueBefore(due) => Self::DueBefore(bound(due)),
            Self::DueAfter(due) => Self::DueAfter(bound(due)),
            other => other,
        }
    }
}

/// Whether this expression explicitly requests initiatives. A missing filter or
/// a solely negative expression preserves the default exclusion.
pub fn initiatives_requested(filter: Option<&Expr<InitiativeLiteral>>) -> bool {
    match filter {
        Some(Expr::Literal(_)) => true,
        Some(Expr::And(a, b) | Expr::Or(a, b)) => {
            initiatives_requested(Some(a)) || initiatives_requested(Some(b))
        }
        Some(Expr::Not(_)) | None => false,
    }
}
