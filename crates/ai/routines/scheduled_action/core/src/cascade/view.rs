//! A chain as one reader may see it.
//!
//! A chain crosses owners: one person's routine posts where another's
//! listens. The reader sees their own runs, the run that started each of
//! them and the runs each of them started; every other run is only counted.
//! A routine someone else owns is never named, and its owner and id never
//! leave the service.

use super::{ChainRoutine, RunChain};
use crate::models::{CascadeRunResponse, CascadeRunRoutine, RunCascadeResponse};
use macro_uuid::Uuid;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod test;

/// `chain` as `reader` (an owner's principal id) may see it. `routines` are
/// the chain's routines that still exist, by id.
pub fn reader_view(
    chain: RunChain,
    routines: &HashMap<Uuid, ChainRoutine>,
    reader: &str,
) -> RunCascadeResponse {
    let owned = |routine_id: Uuid| {
        routines
            .get(&routine_id)
            .is_some_and(|found| found.owner == reader)
    };
    // The reader's runs, and the runs that started one of them.
    let own_runs: HashSet<Uuid> = std::iter::once((chain.root_routine_id, chain.cascade_id))
        .filter(|(routine_id, _)| owned(*routine_id))
        .map(|(_, run_id)| run_id)
        .chain(
            chain
                .runs
                .iter()
                .filter(|run| owned(run.action_id))
                .filter_map(|run| run.run_id),
        )
        .collect();
    let parents: HashSet<Uuid> = chain
        .runs
        .iter()
        .filter(|run| owned(run.action_id))
        .map(|run| run.caused_by.run_id)
        .collect();
    let root_shown = own_runs.contains(&chain.cascade_id) || parents.contains(&chain.cascade_id);
    let shown_run = |run: &super::ChainRun| {
        owned(run.action_id)
            || own_runs.contains(&run.caused_by.run_id)
            || run.run_id.is_some_and(|id| parents.contains(&id))
    };
    let (shown, hidden): (Vec<_>, Vec<_>) = chain.runs.into_iter().partition(shown_run);
    let shown_runs: HashSet<Uuid> = shown
        .iter()
        .filter_map(|run| run.run_id)
        .chain(root_shown.then_some(chain.cascade_id))
        .collect();
    let routine = |routine_id: Uuid, run_id: Option<Uuid>| match routines.get(&routine_id) {
        Some(found) if found.owner == reader => CascadeRunRoutine {
            routine_id: Some(routine_id),
            routine_name: Some(found.name.clone()),
            others: false,
            deleted: false,
            run_id,
        },
        Some(_) => CascadeRunRoutine {
            routine_id: None,
            routine_name: None,
            others: true,
            deleted: false,
            run_id,
        },
        None => CascadeRunRoutine {
            routine_id: None,
            routine_name: None,
            others: false,
            deleted: true,
            run_id,
        },
    };
    RunCascadeResponse {
        cascade_id: chain.cascade_id,
        root: routine(
            chain.root_routine_id,
            root_shown.then_some(chain.cascade_id),
        ),
        hidden_runs: u32::try_from(hidden.len()).unwrap_or(u32::MAX),
        runs: shown
            .into_iter()
            .map(|run| {
                let own = owned(run.action_id);
                CascadeRunResponse {
                    id: run.id,
                    routine: routine(run.action_id, run.run_id),
                    parent_run_id: shown_runs
                        .contains(&run.caused_by.run_id)
                        .then_some(run.caused_by.run_id),
                    parent_routine_id: owned(run.caused_by.routine_id)
                        .then_some(run.caused_by.routine_id),
                    depth: run.depth,
                    via: run.via,
                    event_id: run.event_id.filter(|_| own),
                    outcome: run.blocked.into(),
                    blocked_count: run.blocked_count,
                    created_at: run.created_at,
                }
            })
            .collect(),
    }
}
