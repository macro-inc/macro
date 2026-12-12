//! Completing a membership listing: deleting members it no longer lists, and
//! sending its scope lanes back for records none of them delivered.

use super::{
    SyncApplied, SyncHooks, SyncStateError, SyncWriteError, UnrecordedListing, UnrecordedRecords,
};
use crate::calendar::CalendarRangeStorage;
use crate::engine::{Engine, EngineError};
use crate::predicate::PredicateIndexStorage;
use crate::revision::Revisioned;
use crate::store::SyncStorage;
use crate::sync::{
    LaneDeclaration, StoredSyncLane, SyncLaneDoneReason, SyncLaneKind, SyncRun, parse_time,
};
use crate::value::EntityKey;
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, BTreeSet};

/// Stale members deleted per storage transaction, bounding each write.
const DELETE_CHUNK: usize = 1_000;

impl<S> Engine<S>
where
    S: SyncStorage + CalendarRangeStorage + PredicateIndexStorage,
{
    /// A membership lane's `laneDone`. Membership lanes run whole every time
    /// and save no resume point. A complete listing deletes the members of
    /// its scopes it did not list; with `refetch`, one that lists a record no
    /// scope lane holds, created before their latest watermark (or at an
    /// unknown time), also sends those lanes back for it. The first complete
    /// listing on this cache also has the host judge the cached records of
    /// its types that no scope lane recorded ([`SyncHooks::judge_unrecorded`]).
    pub(super) async fn finish_membership<H: SyncHooks<S>>(
        &mut self,
        run: &mut SyncRun,
        hooks: &H,
        declaration: &LaneDeclaration,
        reason: SyncLaneDoneReason,
        stored: &mut StoredSyncLane,
    ) -> Result<SyncApplied, SyncWriteError<S::Error, H::Error>> {
        let SyncLaneKind::Membership { scopes, refetch } = &declaration.kind else {
            return Ok(SyncApplied::Recorded);
        };
        let lane = run.lane_mut(&declaration.lane)?;
        stored.state.pages = lane.pages;
        stored.state.items = lane.items;
        let listed = std::mem::take(&mut lane.listed);
        let listing = lane.listing_variables.take();
        if reason != SyncLaneDoneReason::Complete {
            return Ok(SyncApplied::Recorded);
        }
        let mut members = self
            .storage
            .load_sync_members(scopes)
            .await
            .map_err(EngineError::Storage)?;
        // A listed record no scope lane holds is one they never fetched,
        // unless it was created after every one of their passes started:
        // then each scope lane's next catch-up (changes since its
        // watermark) brings it. Created between two scope watermarks, the
        // lane with the later one may never catch it up, so it counts.
        let unfetched = *refetch && {
            let members = members.iter().collect::<BTreeSet<_>>();
            let latest_pass = latest_watermark(run, scopes);
            listed.iter().any(|(key, created_at)| {
                !members.contains(key) && created_before(*created_at, latest_pass)
            })
        };
        let mut judgment = None;
        if !stored.judged_unrecorded
            && let Some(variables) = listing
            && let Ok(pass_started_at) = DateTime::parse_from_rfc3339(&declaration.pass_started_at)
            && let Some(found) = self
                .judge_unrecorded(
                    hooks,
                    &UnrecordedListing {
                        variables: &variables,
                        pass_started_at: pass_started_at.with_timezone(&Utc),
                        listed: &listed,
                        members: &members,
                    },
                )
                .await?
        {
            stored.judged_unrecorded = true;
            members.extend(found.unlisted);
            judgment = Some(found.judgment);
        }
        let applied = self
            .delete_unlisted(hooks, &declaration.lane, members, &listed)
            .await?;
        if unfetched && self.refetch_scopes(run, scopes).await? {
            run.refetch = true;
        }
        if judgment.is_some() {
            run.lane_mut(&declaration.lane)?.judgment = judgment;
        }
        Ok(applied)
    }

    /// The host's judgment of the cached records no scope lane recorded,
    /// with the ones a confirmed edit fenced counted as kept: those the
    /// listing may predate, which [`Self::delete_unlisted`] keeps too.
    async fn judge_unrecorded<H: SyncHooks<S>>(
        &mut self,
        hooks: &H,
        listing: &UnrecordedListing<'_>,
    ) -> Result<Option<UnrecordedRecords>, SyncWriteError<S::Error, H::Error>> {
        let Some(mut found) = hooks
            .judge_unrecorded(self, listing)
            .await
            .map_err(SyncWriteError::Hooks)?
        else {
            return Ok(None);
        };
        let members = listing.members.iter().collect::<BTreeSet<_>>();
        found
            .unlisted
            .retain(|key| !listing.lists(key) && !members.contains(key));
        let before = found.unlisted.len();
        found.unlisted.retain(|key| !self.sync_fence.holds(key));
        found.judgment.kept_fenced = (before - found.unlisted.len()) as u64;
        found.judgment.deleted = found.unlisted.len() as u64;
        Ok(Some(found))
    }

    /// Deletes the `members` the listing did not include, as server cache
    /// deletions, which drop their member rows with them. A record an edit
    /// fenced (restored, rejoined) stays: the listing may predate the edit.
    async fn delete_unlisted<H: SyncHooks<S>>(
        &mut self,
        hooks: &H,
        lane_id: &str,
        members: Vec<EntityKey<'static>>,
        listed: &BTreeMap<EntityKey<'static>, Option<DateTime<Utc>>>,
    ) -> Result<SyncApplied, SyncWriteError<S::Error, H::Error>> {
        let stale = members
            .into_iter()
            .filter(|key| !listed.contains_key(key) && !self.sync_fence.holds(key))
            .collect::<Vec<_>>();
        if stale.is_empty() {
            return Ok(SyncApplied::Recorded);
        }
        let mut affected = Revisioned {
            revision: self.revision,
            value: BTreeSet::new(),
        };
        for chunk in stale.chunks(DELETE_CHUNK) {
            let projections = hooks
                .deletion_projections(self, chunk)
                .await
                .map_err(SyncWriteError::Hooks)?;
            let deleted = self
                .delete_keys_with_projection_changes(chunk, projections)
                .await?;
            affected.revision = deleted.revision;
            affected.value.extend(deleted.value);
        }
        Ok(SyncApplied::Deleted {
            lane: lane_id.to_owned(),
            keys: stale,
            affected,
        })
    }

    /// A complete listing named records no lane of `scopes` delivered: one
    /// newly shared with the viewer, say, which a catch-up pass ("changed
    /// since the watermark") never returns while the record itself is
    /// unchanged. Once every scope lane has completed a pass, their
    /// `watermark` and `completedAt` are cleared so the next run fetches them
    /// whole, and so are `resume` and `passStartedAt`: a lane in the middle
    /// of a catch-up would otherwise resume it and, on completing, put its
    /// watermark back. While one has not (`documents-recent` holds only the
    /// newest documents until `documents-rest` completes), its pass still
    /// delivers them, so nothing changes. Returns whether it cleared them.
    ///
    /// `run.saved` takes the cleared state too, so a later save of a scope
    /// lane in this run starts from it. None follows in practice: the server
    /// runs a listing after its scope lanes of the same pass, and the other
    /// pass's scopes in later runs.
    async fn refetch_scopes(
        &mut self,
        run: &mut SyncRun,
        scopes: &[String],
    ) -> Result<bool, SyncStateError<S::Error>> {
        let all_completed = scopes.iter().all(|scope| {
            run.saved
                .get(scope)
                .is_some_and(|stored| stored.state.completed_at.is_some())
        });
        if !all_completed {
            return Ok(false);
        }
        for scope in scopes {
            let Some(stored) = run.saved.get_mut(scope) else {
                continue;
            };
            stored.state.watermark = None;
            stored.state.completed_at = None;
            stored.state.resume = None;
            stored.state.pass_started_at = None;
            self.storage
                .save_sync_lane(stored.encode()?, Vec::new())
                .await
                .map_err(EngineError::Storage)?;
        }
        Ok(true)
    }
}

/// The latest watermark of `scopes` (the start of their newest last
/// completed pass); `None` when one of them has none.
fn latest_watermark(run: &SyncRun, scopes: &[String]) -> Option<DateTime<Utc>> {
    scopes
        .iter()
        .map(|scope| {
            let watermark = run.saved.get(scope)?.state.watermark.as_deref()?;
            parse_time(watermark)
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()
}

/// Whether a record created at `created_at` predates `pass`, so some scope
/// lane's pass could have fetched it. Without either time it may have.
fn created_before(created_at: Option<DateTime<Utc>>, pass: Option<DateTime<Utc>>) -> bool {
    match (created_at, pass) {
        (Some(created_at), Some(pass)) => created_at < pass,
        _ => true,
    }
}
