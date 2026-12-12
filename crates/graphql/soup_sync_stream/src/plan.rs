//! Plans a stream's lanes from its pass and the client's saved lane state:
//! an unfinished pass resumes from its checkpoint, a completed hydrate lane
//! catches up on changes since its watermark, and anything else starts fresh.

#[cfg(test)]
mod test;

use crate::calendar::{CalendarWindow, MaterializedRange, calendar_windows, iso_instant};
use crate::catalog::{
    CALENDAR_PAGE, CALENDAR_QUERY, LaneQuery, LaneSpec, SoupLaneKind, SoupLaneSpec,
    lane_has_members, lane_specs, listing_refetches, with_updated_since,
};
use crate::lane::{
    INPUT_VARIABLE, LaneDraft, LaneError, LaneId, LaneKind, LanePaging, LanePlan, PageBudget,
    soup_continuation,
};
use crate::request::{MAX_LANES, RequestError, SavedLane, SyncRequest};
use chrono::{DateTime, TimeDelta, Utc};
use chrono_tz::Tz;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// How far before its watermark a completed lane catches up. The watermark
/// is when the server planned the pass, no later than what the replica the
/// pages read had replayed then, so an edit committed around that time can
/// carry an `updatedAt` just below it (it is stamped before its transaction
/// commits); re-reading the overlap is cheap and the cache merges what it
/// already holds.
const CATCH_UP_OVERLAP: TimeDelta = TimeDelta::minutes(10);

/// What a resumable lane's page carries as `resume`, and the client sends
/// back: where the pass continues, and what it has sent so far.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Resume {
    cursor: String,
    items: u32,
    pass_started_at: DateTime<Utc>,
}

/// The `resume` of a page after which the lane continues at `cursor`.
pub(crate) fn resume_checkpoint(cursor: &str, items: u32, pass_started_at: &str) -> Value {
    json!({ "cursor": cursor, "items": items, "passStartedAt": pass_started_at })
}

/// The stream's lanes, in load order. Calendar windows take what the lane
/// cap leaves; the farthest are dropped first and come back next run. A pass
/// that starts in this stream is stamped `pass_start`, at or before `now`.
pub(crate) fn plan_lanes(
    request: &SyncRequest,
    now: DateTime<Utc>,
    pass_start: DateTime<Utc>,
    materialized: MaterializedRange,
) -> Result<Vec<LanePlan>, RequestError> {
    let saved = request
        .lanes
        .iter()
        .map(|lane| (lane.id.as_str(), lane))
        .collect::<HashMap<_, _>>();
    let skipped = request
        .skip_lanes
        .iter()
        .map(LaneId::as_str)
        .collect::<HashSet<_>>();
    // A lane runs the client's document for its operation; one the client
    // did not send (a lane newer than the client) is left out.
    let queries = request
        .queries
        .iter()
        .map(|(operation, query)| (operation.as_str(), Arc::<str>::from(query.as_str())))
        .collect::<HashMap<_, _>>();
    // The lane's own operation, or the one older clients send for it.
    let lane_query = |spec: &SoupLaneSpec| {
        [Some(spec.query), spec.older_query]
            .into_iter()
            .flatten()
            .find_map(|lane| {
                queries
                    .get(lane.operation)
                    .map(|query| (lane, query.clone()))
            })
    };
    let runs = |spec: &SoupLaneSpec| {
        lane_query(spec).is_some()
            && !skipped.contains(spec.id)
            && !completed_during_run(saved.get(spec.id).copied(), request.completed_since)
    };
    let specs = lane_specs(request.pass);

    // Calendar windows take the lanes the Soup lanes that run leave.
    let soup_lanes = specs
        .iter()
        .filter(|spec| matches!(spec, LaneSpec::Soup(spec) if runs(spec)))
        .count();
    let mut budget = MAX_LANES.saturating_sub(soup_lanes);
    let mut drafts = Vec::new();
    for spec in specs {
        match spec {
            LaneSpec::Soup(spec) => {
                let Some((operation, query)) = lane_query(&spec).filter(|_| runs(&spec)) else {
                    continue;
                };
                let state = saved.get(spec.id).copied();
                drafts.push(soup_lane(&spec, operation, query, state, now, pass_start)?);
            }
            LaneSpec::Calendar { id_prefix, months } => {
                let (Some(calendar), Some(query)) =
                    (&request.calendar, queries.get(CALENDAR_QUERY.operation))
                else {
                    continue;
                };
                let Ok(zone) = calendar.time_zone.parse::<Tz>() else {
                    tracing::warn!(
                        sync.time_zone = calendar.time_zone.as_str(),
                        "soup sync stream skipped calendar windows for an unknown time zone"
                    );
                    continue;
                };
                let windows =
                    calendar_windows(zone, &calendar.coverage, now, materialized, months, budget);
                budget = budget.saturating_sub(windows.len());
                for (index, window) in windows.into_iter().enumerate() {
                    drafts.push(calendar_lane(
                        id_prefix,
                        index,
                        window,
                        query.clone(),
                        pass_start,
                    )?);
                }
            }
        }
    }
    drafts
        .into_iter()
        .map(|draft| {
            let lane = draft.id.to_string();
            LanePlan::new(draft).map_err(|source| match source {
                // The client's document: a bad request.
                LaneError::QueryParse(_)
                | LaneError::OperationNotSelected(_)
                | LaneError::PagedField(_) => RequestError::LaneQuery { lane, source },
                _ => RequestError::Catalog { lane, source },
            })
        })
        .collect()
}

/// The lane completed during this run (since `since`) and has not started
/// another pass: it is current.
fn completed_during_run(state: Option<&SavedLane>, since: Option<DateTime<Utc>>) -> bool {
    let (Some(state), Some(since)) = (state, since) else {
        return false;
    };
    state.resume.is_none() && state.completed_at.is_some_and(|at| at >= since)
}

/// One Soup lane from its saved state. Only [`SoupLaneKind::Hydrate`] lanes
/// resume or catch up; the others start fresh every run.
fn soup_lane(
    spec: &SoupLaneSpec,
    operation: &LaneQuery,
    query: Arc<str>,
    state: Option<&SavedLane>,
    now: DateTime<Utc>,
    pass_start: DateTime<Utc>,
) -> Result<LaneDraft, RequestError> {
    let invalid_input = || RequestError::Catalog {
        lane: spec.id.to_owned(),
        source: LaneError::InvalidInput,
    };
    let resumable = spec.kind.resumes();
    let input = (spec.input)(now);
    let carried = input.carried().map_err(|_| invalid_input())?;
    let state = state.filter(|_| resumable);
    let resume = state
        .and_then(|state| state.resume.clone())
        .and_then(|resume| serde_json::from_value::<Resume>(resume).ok());

    // An unfinished pass continues at its checkpoint; a completed one catches
    // up on changes since its watermark; anything else starts fresh.
    let (input, items_before, pass_started_at) = match resume {
        Some(resume) => (
            soup_continuation(&carried, resume.cursor),
            resume.items,
            resume.pass_started_at,
        ),
        None => {
            let input = match state.map(|state| (state.completed_at, state.watermark)) {
                Some((Some(_), Some(watermark))) => {
                    with_updated_since(input, watermark - CATCH_UP_OVERLAP)
                }
                _ => input,
            };
            let initial = input.to_json().map_err(|_| invalid_input())?;
            (json!({ "initial": initial }), 0, pass_start)
        }
    };

    Ok(LaneDraft {
        id: catalog_id(spec.id)?,
        query,
        operation_name: operation.operation,
        variables: Map::from_iter([(INPUT_VARIABLE.to_owned(), input)]),
        paging: LanePaging::Soup { carried },
        kind: match spec.kind {
            SoupLaneKind::Hydrate | SoupLaneKind::HydrateWhole => LaneKind::Hydrate {
                members: lane_has_members(spec.id),
            },
            SoupLaneKind::Membership(scopes) => LaneKind::Membership {
                scopes: scopes
                    .iter()
                    .copied()
                    .map(catalog_id)
                    .collect::<Result<_, _>>()?,
                refetch: listing_refetches(scopes),
            },
        },
        max_items: spec.max_items,
        items_before,
        resumable,
        pass_started_at: iso_instant(pass_started_at),
        budget: spec.budget,
    })
}

/// One calendar window. Coverage is its checkpoint: an unfinished window is
/// fetched whole again, so its committed watermark is the lowest of every
/// page.
fn calendar_lane(
    id_prefix: &str,
    index: usize,
    window: CalendarWindow,
    query: Arc<str>,
    pass_start: DateTime<Utc>,
) -> Result<LaneDraft, RequestError> {
    let mut input = window.input;
    input.insert("first".to_owned(), Value::from(CALENDAR_PAGE));
    Ok(LaneDraft {
        id: catalog_id(&format!("{id_prefix}-{index}"))?,
        query,
        operation_name: CALENDAR_QUERY.operation,
        variables: Map::from_iter([(INPUT_VARIABLE.to_owned(), Value::Object(input.clone()))]),
        paging: LanePaging::Calendar { input },
        kind: LaneKind::Calendar {
            coverage: window.coverage.to_vec(),
        },
        max_items: None,
        items_before: 0,
        resumable: false,
        pass_started_at: iso_instant(pass_start),
        budget: PageBudget::Operation,
    })
}

fn catalog_id(id: &str) -> Result<LaneId, RequestError> {
    LaneId::try_from(id.to_owned()).map_err(|error| RequestError::Catalog {
        lane: id.to_owned(),
        source: error.into(),
    })
}
