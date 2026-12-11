//! Durable permission generations shared by all clients of one cache owner.
//!
//! Hosts hold their existing engine lock across snapshot writes and retirement. Policy
//! values are opaque here; the application obtains them from its server.

use super::*;
use crate::value::CacheValue;

/// Stored access policy the cache was filled under.
pub const AUTHORITY_META_KEY: &str = "__meta:authority";
const AUTHORITY_FIELD: &str = "state";
const AUTHORITY_VISIBILITY_REVISION_FIELD: &str = "visibilityRevision";

#[cfg(test)]
mod test;

/// The permission scope attached to cached response content, independently of
/// storage lifetime and the durable mutation queue.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CacheAuthority {
    /// Anonymous physical cache profile, independent of the signed-in account.
    pub identity: String,
    /// Account witness bound inside that profile when this generation began.
    pub account: Option<String>,
    /// Capture before acquiring source data; never relabel an older response.
    pub generation: Uuid,
    /// Server-defined policy value; absent before the first permission proof.
    pub policy: Option<String>,
    /// Monotonic team visibility revision proven with `policy`, when supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility_revision: Option<u64>,
    /// False until the first proof for this account. Earlier builds also
    /// wrote it false, with the new policy, while a cleanup ran.
    pub ready: bool,
}

impl CacheAuthority {
    /// Drop `visibility_revision` from wire payloads sent to legacy OTA bundles
    /// whose strict schema predates the optional field.
    pub fn without_visibility_revision(mut self) -> Self {
        self.visibility_revision = None;
        self
    }

    pub(super) fn for_account(mut self, account: Option<String>) -> Self {
        if self.account == account {
            return self;
        }
        if !(self.account.is_none() && account.is_some() && self.policy.is_none()) {
            self.generation = Uuid::now_v7();
            if self.ready {
                self.policy = None;
                self.visibility_revision = None;
            }
            self.ready = false;
        }
        self.account = account;
        self
    }

    pub(super) fn record(&self) -> (EntityKey<'static>, Record) {
        // Keep `"state"` in the exact 5-field shape that strict pre-revision
        // builds decode (`deny_unknown_fields`), storing `visibilityRevision`
        // in a sibling record field that older builds ignore on read and drop
        // automatically whenever they overwrite `AUTHORITY_META_KEY`.
        let value = serde_json::json!({
            "identity": self.identity, "account": self.account,
            "generation": self.generation, "policy": self.policy, "ready": self.ready,
        });
        let mut fields = BTreeMap::from([(AUTHORITY_FIELD.into(), CacheValue::opaque(&value))]);
        if let Some(revision) = self.visibility_revision {
            fields.insert(
                AUTHORITY_VISIBILITY_REVISION_FIELD.into(),
                CacheValue::opaque(&serde_json::json!(revision)),
            );
        }
        (EntityKey(AUTHORITY_META_KEY.into()), Record { fields })
    }
}

/// Shared browser/native transport for a completed permission transition.
#[derive(Debug, serde::Serialize)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuthorityTransitionWire {
    /// Current durable permission scope.
    pub authority: CacheAuthority,
    /// Effective cache revision after retirement.
    pub revision: String,
    /// Host operation names whose previous results must be discarded.
    pub affected_ops: Vec<String>,
    /// Whether the authority changed or incomplete retirement resumed.
    pub changed: bool,
}

/// Source-of-truth schemas for browser/native permission transport.
#[cfg(any(test, feature = "schema"))]
pub fn transport_schemas() -> serde_json::Value {
    serde_json::json!({"schemas": {
        "TaskDependencyRecipe": schemars::schema_for!(crate::task_dependency::TaskDependencyRecipe),
        "CacheAuthority": schemars::schema_for!(CacheAuthority),
        "AuthorityTransition": schemars::schema_for!(AuthorityTransitionWire),
    }})
}

/// A completed transition also invalidates every retained incremental view.
#[derive(Debug)]
pub struct AuthorityTransition {
    /// The new scope, or the unchanged scope for an equivalent current proof.
    pub authority: CacheAuthority,
    /// Effective cache revision after retirement.
    pub revision: CacheRevision,
    /// Active reads that must discard their previously delivered snapshots.
    pub affected_ops: BTreeSet<OpId>,
    /// Whether this proof changed the generation.
    pub changed: bool,
}

/// Derived optimistic state that must share the response's permission scope.
#[derive(Default)]
pub struct OptimisticEffects {
    /// Predicate/projection shadows derived from the optimistic response.
    pub projections: Vec<OptimisticProjectionMutation>,
    /// Calendar occurrences invalidated by that response's optimistic changes.
    pub uncertain_calendar_event_keys: Vec<EntityKey<'static>>,
}

impl<S: Storage> Engine<S> {
    /// Last durably committed authority, for infallible notifications under the owner lock.
    pub fn authority_snapshot(&self) -> Option<&CacheAuthority> {
        self.authority.get().and_then(Option::as_ref)
    }
    pub(super) async fn stored_authority(
        &self,
    ) -> Result<Option<CacheAuthority>, EngineError<S::Error>> {
        if let Some(authority) = self.authority.get() {
            return Ok(authority.clone());
        }
        let rows = self
            .storage
            .get_batch(&[EntityKey(AUTHORITY_META_KEY.into())])
            .await
            .map_err(EngineError::Storage)?;
        let authority = match rows.into_iter().next().flatten() {
            None => None,
            Some(record) => {
                let mut parsed: CacheAuthority = match record.fields.get(AUTHORITY_FIELD) {
                    Some(CacheValue::Opaque(value)) => {
                        serde_json::from_str(value).map_err(|_| EngineError::InvalidAuthority)?
                    }
                    _ => return Err(EngineError::InvalidAuthority),
                };
                match record.fields.get(AUTHORITY_VISIBILITY_REVISION_FIELD) {
                    Some(CacheValue::Opaque(raw)) => {
                        parsed.visibility_revision = Some(
                            serde_json::from_str(raw).map_err(|_| EngineError::InvalidAuthority)?,
                        );
                    }
                    Some(_) => return Err(EngineError::InvalidAuthority),
                    None => {}
                }
                Some(parsed)
            }
        };
        let _ = self.authority.set(authority.clone());
        Ok(authority)
    }

    /// The closed marker of a cleanup an earlier build began and a storage or
    /// process failure interrupted. Owners clear the cache under it before
    /// returning cached content after reopening.
    pub async fn unfinished_retirement(
        &self,
    ) -> Result<Option<CacheAuthority>, EngineError<S::Error>> {
        Ok(self
            .stored_authority()
            .await?
            .filter(|state| !state.ready && state.policy.is_some()))
    }

    async fn store_authority(
        &mut self,
        authority: &CacheAuthority,
    ) -> Result<(), EngineError<S::Error>> {
        self.storage
            .put_batch_durable(vec![authority.record()])
            .await
            .map_err(EngineError::Storage)?;
        self.authority = std::sync::OnceLock::from(Some(authority.clone()));
        Ok(())
    }

    /// Capture the shared generation before requesting permission or content.
    /// This does not gate reads or start a server proof, bind
    /// another account or clear any records, drafts, or queued commands.
    pub async fn current_authority(
        &mut self,
        identity: &str,
    ) -> Result<CacheAuthority, EngineError<S::Error>> {
        if identity.is_empty() {
            return Err(EngineError::StaleAuthority);
        }
        let account = self.current_identity().await?;
        if let Some(authority) = self.stored_authority().await? {
            if authority.identity != identity {
                return Err(EngineError::StaleAuthority);
            }
            if authority.account == account {
                return Ok(authority);
            }
            let authority = authority.for_account(account);
            self.store_authority(&authority).await?;
            return Ok(authority);
        }
        let authority = CacheAuthority {
            identity: identity.to_owned(),
            account,
            generation: Uuid::now_v7(),
            policy: None,
            visibility_revision: None,
            ready: false,
        };
        self.store_authority(&authority).await?;
        Ok(authority)
    }

    /// Compare a response generation under the same owner lock as its write.
    /// Reads and network requests never wait for permission proof or readiness.
    pub async fn snapshot_is_current(
        &mut self,
        generation: Option<Uuid>,
    ) -> Result<bool, EngineError<S::Error>> {
        let Some(generation) = generation else {
            // Deployed native bundles may omit this IPC argument. Protocol 18
            // browser requests must supply a stamp before reaching the core.
            return Ok(true);
        };
        let account = self.current_identity().await?;
        Ok(self
            .stored_authority()
            .await?
            .is_some_and(|state| state.generation == generation && state.account == account))
    }

    /// Keep an authored command from an older window without letting its copied
    /// response, link recipes, or projection shadows restore retired content.
    pub async fn enqueue_optimistic_mutation_in_generation(
        &mut self,
        origin_op: Option<OpId>,
        input: BeginOptimisticWrite<'_>,
        claim: MutationClaimRequest,
        mut effects: OptimisticEffects,
        generation: Option<Uuid>,
    ) -> Result<EnqueueOptimisticMutationResult<EngineError<S::Error>>, EngineError<S::Error>> {
        let accepted = self.snapshot_is_current(generation).await?;
        let empty = Json::Object(Default::default());
        // Query-rooted recipes normally derive these fresh reads during
        // enqueue. Preserve them before dropping the stale copied recipe.
        let revalidations = (!accepted).then(|| {
            deduplicate_revalidations(
                input.revalidations.iter().cloned().chain(
                    input
                        .link_patches
                        .iter()
                        .filter_map(OptimisticLinkPatch::revalidation),
                ),
            )
        });
        let input = BeginOptimisticWrite {
            task_dependency_recipe: if accepted {
                input.task_dependency_recipe
            } else {
                None
            },
            data: if accepted { input.data } else { &empty },
            link_patches: if accepted { input.link_patches } else { &[] },
            revalidations: revalidations.as_deref().unwrap_or(input.revalidations),
            ..input
        };
        if !accepted {
            effects.projections.clear();
            effects.uncertain_calendar_event_keys.clear();
        }
        self.enqueue_optimistic_mutation_with_calendar(
            origin_op,
            input,
            claim,
            effects.projections,
            effects.uncertain_calendar_event_keys,
        )
        .await
    }

    /// Settle a successful server command even if permission changed while its
    /// response was pending. Stale content is discarded; canonical identities
    /// and queue settlement remain atomic and durable.
    pub async fn commit_optimistic_write_in_generation(
        &mut self,
        transaction: OptimisticTransactionId,
        claim: MutationClaimToken,
        response: NetworkWrite<'_>,
        projections: Vec<ProjectionMutation>,
        generation: Option<Uuid>,
    ) -> Result<CommitOptimisticWriteResult, EngineError<S::Error>> {
        let publish_snapshot = self.snapshot_is_current(generation).await?;
        self.settle_optimistic_response(transaction, claim, response, projections, publish_snapshot)
            .await
    }
}

impl<S: Storage> Engine<S> {
    /// Apply a fresh server proof only to the generation captured before its
    /// request; a conflict needs another server request, never the same proof
    /// replayed against a newer generation. The application decides whether
    /// the change retires what the cache holds (`clear`). Without it the
    /// policy is recorded, and a first proof keeps the generation, so initial
    /// non-denials preserve offline snapshots. A proof of the settled
    /// authority (ready, same policy and revision) changes nothing, whatever
    /// `clear` says.
    ///
    /// A clearing transition empties the cache as an account change does, in
    /// the same storage transaction that records the new generation, so no
    /// reopening can find old content under it, and nothing waits on a
    /// half-done cleanup. What the person authored stays
    /// ([`Storage::clear_keeping_queue`]): queued mutations are still sent and
    /// settle their identities, with their copied overlays retired (`keep`
    /// keeps the application's recovery metadata from them).
    pub async fn transition_authority(
        &mut self,
        identity: &str,
        expected: Uuid,
        policy: String,
        clear: bool,
        keep: crate::queue::KeepAuthored,
    ) -> Result<AuthorityTransition, EngineError<S::Error>> {
        self.transition_authority_with_revision(identity, expected, policy, None, clear, keep)
            .await
    }

    /// [`Self::transition_authority`] carrying an optional monotonic visibility
    /// revision proven alongside `policy`.
    pub async fn transition_authority_with_revision(
        &mut self,
        identity: &str,
        expected: Uuid,
        policy: String,
        visibility_revision: Option<u64>,
        clear: bool,
        keep: crate::queue::KeepAuthored,
    ) -> Result<AuthorityTransition, EngineError<S::Error>> {
        let current = self.current_authority(identity).await?;
        if current.generation != expected || policy.is_empty() {
            return Err(EngineError::StaleAuthority);
        }
        if current.ready
            && current.policy.as_ref() == Some(&policy)
            && current.visibility_revision == visibility_revision
        {
            return Ok(AuthorityTransition {
                authority: current,
                revision: self.revision,
                affected_ops: BTreeSet::new(),
                changed: false,
            });
        }
        // Earlier builds wrote a closed marker before a selective cleanup;
        // one an interruption left still owes its clear, whatever proof
        // follows it.
        let clear = clear || (current.policy.is_some() && !current.ready);
        let keep_generation = !clear
            && (current.policy.is_none()
                || (current.ready && current.policy.as_ref() == Some(&policy)));
        let authority = CacheAuthority {
            identity: identity.to_owned(),
            account: current.account,
            generation: if keep_generation {
                current.generation
            } else {
                Uuid::now_v7()
            },
            policy: Some(policy),
            visibility_revision,
            ready: true,
        };
        if !clear {
            self.store_authority(&authority).await?;
            return Ok(AuthorityTransition {
                changed: authority.generation != expected,
                authority,
                revision: self.revision,
                affected_ops: BTreeSet::new(),
            });
        }
        self.ensure_revision_can_advance()?;
        self.storage
            .clear_keeping_queue(vec![authority.record()], keep)
            .await
            .map_err(EngineError::Storage)?;
        self.authority = std::sync::OnceLock::from(Some(authority.clone()));
        self.contact_fence = Uuid::now_v7();
        self.hot.clear();
        self.kept_reads = None;
        self.live_queries = live_query::LiveQueries::default();
        self.window_observations = window_observation::WindowObservations::default();
        self.query_watches = watch_query::QueryWatches::default();
        // The queued layers were rewritten without their copied content.
        self.optimistic.clear();
        self.optimistic_hydrated = false;
        // A running sync read its pages under the old access: it must write
        // none of them, even one begun before the cache had an authority.
        self.reset_epoch = Uuid::now_v7();
        // The account is unchanged. Keep recent edit fences so a new run
        // reading a lagging replica cannot undo an edit refetched after the
        // clear; their normal expiry and completed-run release still apply.
        let affected_ops = self.deps.all_ops();
        self.advance_revision()?;
        Ok(AuthorityTransition {
            authority,
            revision: self.revision,
            affected_ops,
            changed: true,
        })
    }
}
