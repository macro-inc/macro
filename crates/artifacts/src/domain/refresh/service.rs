//! The refresh use cases.

#[cfg(test)]
mod test;

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use entity_access::domain::models::{EntityAccessAuth, EntityAccessReceipt};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::{OwnerAccessLevel, ViewAccessLevel};
use tracing::field::Empty;
use uuid::Uuid;

use crate::domain::error::ArtifactError;
use crate::domain::models::{ArtifactVersion, Declares, RefreshDeclaration};
use crate::domain::ports::{ArtifactDocument, ArtifactDocuments, ArtifactVersions, VersionSaved};
use crate::domain::refresh::api::RefreshApi;
use crate::domain::refresh::models::{
    RefreshAnswer, RefreshConfig, RefreshOutcome, RefreshOverview, RefreshPreview,
    RefreshRunStatus, RefreshState, RefreshStatus, RefreshStop, RoutineFacts, RoutineGrant,
    RoutineRevokeReason, RunStart,
};
use crate::domain::refresh::ports::{OwnerRoutines, RoutineGrantStore};
use crate::domain::shared_reads::models::Person;
use crate::domain::shared_reads::ports::{SharedReadNotices, SharedReadPeople};

/// Refreshes over their ports.
pub struct RefreshService<Store, Versions, Documents, Routines, People, Notices> {
    store: Store,
    versions: Versions,
    documents: Documents,
    routines: Routines,
    people: People,
    notices: Notices,
}

/// Whether an approved grant may run its routine now, and if not, why.
enum Runnable {
    /// It may: the routine as its approver sees it.
    Yes(RoutineFacts),
    /// It may not now.
    Stopped(RefreshStop),
    /// The grant stopped for good and was revoked.
    Revoked,
}

impl<Store, Versions, Documents, Routines, People, Notices>
    RefreshService<Store, Versions, Documents, Routines, People, Notices>
where
    Store: RoutineGrantStore,
    Versions: ArtifactVersions,
    Documents: ArtifactDocuments,
    Routines: OwnerRoutines,
    People: SharedReadPeople,
    Notices: SharedReadNotices,
{
    /// The service over its adapters.
    pub fn new(
        store: Store,
        versions: Versions,
        documents: Documents,
        routines: Routines,
        people: People,
        notices: Notices,
    ) -> Self {
        Self {
            store,
            versions,
            documents,
            routines,
            people,
            notices,
        }
    }

    async fn document(&self, document_id: &str) -> Result<ArtifactDocument, ArtifactError> {
        self.documents
            .get(document_id)
            .await?
            .ok_or(ArtifactError::NotFound)
    }

    /// What the served version declares.
    async fn declares(&self, document_id: &str) -> Result<Declares, ArtifactError> {
        let Some(number) = self.versions.current_number(document_id).await? else {
            return Ok(Declares::default());
        };
        Ok(self
            .versions
            .version(document_id, number)
            .await?
            .map(|version| version.declares)
            .unwrap_or_default())
    }

    /// The artifact, when the receipt's caller is its recorded owner: a
    /// person signed in to the app, never a bot acting for them, a team or a
    /// folder's owner.
    async fn owned(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
    ) -> Result<(ArtifactDocument, MacroUserIdStr<'static>), ArtifactError> {
        let EntityAccessAuth::Authenticated(caller) = receipt.auth() else {
            return Err(ArtifactError::NotArtifactOwner);
        };
        let document = self.document(&receipt.entity().entity_id).await?;
        if document.owner.as_ref() != Some(caller) {
            return Err(ArtifactError::NotArtifactOwner);
        }
        Ok((document, caller.clone()))
    }

    /// The refresh `name` declares now.
    async fn declared(
        &self,
        document_id: &str,
        name: &str,
    ) -> Result<RefreshDeclaration, ArtifactError> {
        self.declares(document_id)
            .await?
            .refresh
            .get(name)
            .copied()
            .ok_or_else(|| ArtifactError::RefreshNotDeclared(name.to_owned()))
    }

    /// The routine, when `owner` owns it.
    async fn owned_routine(
        &self,
        owner: &MacroUserIdStr<'static>,
        routine_id: Uuid,
    ) -> Result<RoutineFacts, ArtifactError> {
        let routine = self
            .routines
            .routine(owner, routine_id)
            .await?
            .ok_or(ArtifactError::RoutineNotOwned)?;
        if routine.owner.as_ref() != Some(owner) {
            return Err(ArtifactError::RoutineNotOwned);
        }
        Ok(routine)
    }

    /// The live grant `name` serves, or why there is none.
    async fn served_grant(
        &self,
        document_id: &str,
        name: &str,
    ) -> Result<RoutineGrant, ArtifactError> {
        match self.store.live_grant(document_id, name).await? {
            Some(grant) => Ok(grant),
            None => Err(self.unserved(document_id, name).await?),
        }
    }

    /// Why no live grant serves `name`: it waits for its owner while the
    /// page still declares it, a revoked grant's included.
    async fn unserved(
        &self,
        document_id: &str,
        name: &str,
    ) -> Result<ArtifactError, ArtifactError> {
        if self.declares(document_id).await?.refresh.contains_key(name) {
            let owner = match self.document(document_id).await?.owner {
                Some(owner) => Some(self.people.name(&owner).await?),
                None => None,
            };
            return Ok(ArtifactError::RefreshWaiting {
                name: name.to_owned(),
                owner,
            });
        }
        Ok(ArtifactError::RefreshNotDeclared(name.to_owned()))
    }

    /// Whether `grant` may run its routine now. A grant whose approver left
    /// their team, no longer owns the artifact, or no longer owns the routine
    /// is revoked; a paused or changed routine only stops it until it is
    /// resumed or approved again.
    async fn runnable(
        &self,
        grant: &RoutineGrant,
        now: DateTime<Utc>,
    ) -> Result<Runnable, ArtifactError> {
        if let Some(team_id) = grant.team_id
            && self.people.team_of(&grant.approved_by).await? != Some(team_id)
        {
            self.store
                .revoke(grant.id, RoutineRevokeReason::LeftTeam, now)
                .await?;
            return Ok(Runnable::Revoked);
        }
        let document = self.document(&grant.document_id).await?;
        if document.owner.as_ref() != Some(&grant.approved_by) {
            return Ok(Runnable::Stopped(RefreshStop::RoutineUnavailable));
        }
        let routine = match self
            .routines
            .routine(&grant.approved_by, grant.routine_id)
            .await?
        {
            Some(routine) if routine.owner.as_ref() == Some(&grant.approved_by) => routine,
            _ => {
                self.store
                    .revoke(grant.id, RoutineRevokeReason::AccessLost, now)
                    .await?;
                return Ok(Runnable::Revoked);
            }
        };
        if routine.revision != grant.config.revision {
            return Ok(Runnable::Stopped(RefreshStop::RoutineChanged));
        }
        // Running a routine by hand works while it is paused, so the page's
        // request checks that it is enabled itself.
        if !routine.enabled {
            return Ok(Runnable::Stopped(RefreshStop::Paused));
        }
        Ok(Runnable::Yes(routine))
    }

    /// One refresh's state, from what the current version declares and its
    /// live grant.
    async fn state(
        &self,
        name: &str,
        declared: Option<RefreshDeclaration>,
        grant: Option<RoutineGrant>,
    ) -> Result<RefreshState, ArtifactError> {
        let Some(grant) = grant else {
            return Ok(RefreshState {
                name: name.to_owned(),
                status: RefreshStatus::Waiting,
                declared,
                grant: None,
                routine_name: None,
                last_run_at: None,
            });
        };
        let routine = self
            .routines
            .routine(&grant.approved_by, grant.routine_id)
            .await?;
        let status = match (&routine, declared) {
            (None, _) => RefreshStatus::RoutineUnavailable,
            (Some(routine), _) if routine.owner.as_ref() != Some(&grant.approved_by) => {
                RefreshStatus::RoutineUnavailable
            }
            (Some(routine), _) if routine.revision != grant.config.revision => {
                RefreshStatus::RoutineChanged
            }
            (Some(routine), _) if !routine.enabled => RefreshStatus::Paused,
            (Some(_), None) => RefreshStatus::Undeclared,
            (Some(_), Some(declared)) if grant.serves(&declared) => RefreshStatus::Approved,
            (Some(_), Some(_)) => RefreshStatus::Changed,
        };
        Ok(RefreshState {
            name: name.to_owned(),
            status,
            declared,
            routine_name: routine.as_ref().map(|routine| routine.name.clone()),
            last_run_at: routine.and_then(|routine| routine.last_started_at),
            grant: Some(grant),
        })
    }
}

impl<Store, Versions, Documents, Routines, People, Notices> RefreshApi
    for RefreshService<Store, Versions, Documents, Routines, People, Notices>
where
    Store: RoutineGrantStore,
    Versions: ArtifactVersions,
    Documents: ArtifactDocuments,
    Routines: OwnerRoutines,
    People: SharedReadPeople,
    Notices: SharedReadNotices,
{
    #[tracing::instrument(
        name = "artifact.refresh.overview",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, refreshes = Empty),
        err
    )]
    async fn overview(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<RefreshOverview, ArtifactError> {
        let document = self.document(&receipt.entity().entity_id).await?;
        let declares = self.declares(&document.document_id).await?;
        let mut grants: BTreeMap<String, RoutineGrant> = self
            .store
            .live_grants(&document.document_id)
            .await?
            .into_iter()
            .map(|grant| (grant.name.clone(), grant))
            .collect();
        let names: BTreeSet<String> = declares
            .refresh
            .keys()
            .chain(grants.keys())
            .cloned()
            .collect();
        let mut refreshes = Vec::with_capacity(names.len());
        for name in names {
            let declared = declares.refresh.get(&name).copied();
            let grant = grants.remove(&name);
            refreshes.push(self.state(&name, declared, grant).await?);
        }
        tracing::Span::current().record("refreshes", refreshes.len());

        let owner = match &document.owner {
            Some(owner) => Some(Person {
                user_id: owner.clone(),
                name: self.people.name(owner).await?,
            }),
            None => None,
        };
        let caller_is_owner = matches!(
            receipt.auth(),
            EntityAccessAuth::Authenticated(caller) if document.owner.as_ref() == Some(caller)
        );
        Ok(RefreshOverview {
            owner,
            caller_is_owner,
            refreshes,
        })
    }

    #[tracing::instrument(
        name = "artifact.refresh.preview",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, name),
        err
    )]
    async fn preview(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
    ) -> Result<RefreshPreview, ArtifactError> {
        let (document, owner) = self.owned(receipt).await?;
        let declared = self.declared(&document.document_id, name).await?;
        let routine = self.owned_routine(&owner, declared.routine).await?;
        Ok(RefreshPreview {
            name: name.to_owned(),
            routine_id: declared.routine,
            gap_seconds: declared.gap_seconds,
            routine,
        })
    }

    #[tracing::instrument(
        name = "artifact.refresh.approve",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, name, routine_id = %routine_id, grant_id = Empty),
        err
    )]
    async fn approve(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
        routine_id: Uuid,
        gap_seconds: u32,
        now: DateTime<Utc>,
    ) -> Result<RefreshState, ArtifactError> {
        let (document, owner) = self.owned(receipt).await?;
        let declared = self.declared(&document.document_id, name).await?;
        if declared.routine != routine_id || declared.gap_seconds != gap_seconds {
            return Err(ArtifactError::RefreshDeclarationChanged(name.to_owned()));
        }
        let routine = self.owned_routine(&owner, routine_id).await?;
        let grant = RoutineGrant {
            id: Uuid::now_v7(),
            document_id: document.document_id.clone(),
            name: name.to_owned(),
            routine_id,
            config: RefreshConfig {
                gap_seconds,
                revision: routine.revision,
            },
            team_id: self.people.team_of(&owner).await?,
            approved_by: owner,
            approved_at: now,
        };
        tracing::Span::current().record("grant_id", tracing::field::display(grant.id));
        self.store.approve(&grant).await?;
        self.state(name, Some(declared), Some(grant)).await
    }

    #[tracing::instrument(
        name = "artifact.refresh.revoke",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, name, grant_id = Empty),
        err
    )]
    async fn revoke(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
        now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        let (document, _) = self.owned(receipt).await?;
        let grant = self
            .store
            .live_grant(&document.document_id, name)
            .await?
            .ok_or_else(|| ArtifactError::RefreshNotDeclared(name.to_owned()))?;
        tracing::Span::current().record("grant_id", tracing::field::display(grant.id));
        self.store
            .revoke(grant.id, RoutineRevokeReason::Revoked, now)
            .await?;
        Ok(())
    }

    #[tracing::instrument(
        name = "artifact.routine_refresh",
        skip_all,
        fields(
            document_id = %receipt.entity().entity_id,
            name,
            grant_id = Empty,
            routine_id = Empty,
            outcome = Empty,
        ),
        err
    )]
    async fn request(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        name: &str,
        now: DateTime<Utc>,
    ) -> Result<RefreshAnswer, ArtifactError> {
        let span = tracing::Span::current();
        let grant = self
            .served_grant(&receipt.entity().entity_id, name)
            .await
            .inspect_err(|_| {
                span.record("outcome", "refused");
            })?;
        span.record("grant_id", tracing::field::display(grant.id));
        span.record("routine_id", tracing::field::display(grant.routine_id));
        let routine = match self.runnable(&grant, now).await? {
            Runnable::Yes(routine) => routine,
            Runnable::Stopped(stop) => {
                span.record("outcome", "refused");
                return Err(ArtifactError::RefreshStopped {
                    name: name.to_owned(),
                    stop,
                });
            }
            Runnable::Revoked => {
                span.record("outcome", "refused");
                return Err(self.unserved(&grant.document_id, name).await?);
            }
        };
        let last_run_at = routine.last_started_at;
        let outcome = if routine.running {
            RefreshOutcome::Running
        } else if last_run_at.is_some_and(|last| now - last < grant.config.gap()) {
            RefreshOutcome::Fresh
        } else {
            match self
                .routines
                .run_now(&grant.approved_by, grant.routine_id)
                .await?
            {
                RunStart::Started => RefreshOutcome::Started,
                RunStart::AlreadyRunning => RefreshOutcome::Running,
                RunStart::Refused(refusal) => {
                    span.record("outcome", "refused");
                    return Err(ArtifactError::RefreshRefused(refusal));
                }
            }
        };
        span.record("outcome", tracing::field::debug(outcome));
        Ok(RefreshAnswer {
            outcome,
            last_run_at,
        })
    }

    #[tracing::instrument(
        name = "artifact.refresh.status",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, name),
        err
    )]
    async fn status(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        name: &str,
        now: DateTime<Utc>,
    ) -> Result<RefreshRunStatus, ArtifactError> {
        let grant = self.served_grant(&receipt.entity().entity_id, name).await?;
        match self.runnable(&grant, now).await? {
            Runnable::Yes(routine) => Ok(RefreshRunStatus {
                last_run_at: routine.last_started_at,
                running: routine.running,
            }),
            Runnable::Stopped(stop) => Err(ArtifactError::RefreshStopped {
                name: name.to_owned(),
                stop,
            }),
            Runnable::Revoked => Err(self.unserved(&grant.document_id, name).await?),
        }
    }
}

/// When someone other than the owner, or an agent acting for them, adds or
/// changes a declared refresh that no live grant already serves as declared,
/// the owner is told it waits for them.
impl<Store, Versions, Documents, Routines, People, Notices> VersionSaved
    for RefreshService<Store, Versions, Documents, Routines, People, Notices>
where
    Store: RoutineGrantStore,
    Versions: ArtifactVersions,
    Documents: ArtifactDocuments,
    Routines: OwnerRoutines,
    People: SharedReadPeople,
    Notices: SharedReadNotices,
{
    #[tracing::instrument(
        name = "artifact.refresh.version_saved",
        skip_all,
        fields(document_id = %version.document_id, version = version.number, waiting = Empty)
    )]
    async fn saved(&self, base: Option<&ArtifactVersion>, version: &ArtifactVersion) {
        let changed: Vec<(&String, &RefreshDeclaration)> = version
            .declares
            .refresh
            .iter()
            .filter(|(name, declared)| {
                base.and_then(|base| base.declares.refresh.get(*name))
                    .is_none_or(|before| before != *declared)
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        let result = async {
            let document = self.document(&version.document_id).await?;
            let Some(owner) = document.owner else {
                return Ok::<_, ArtifactError>(());
            };
            let publisher = &version.publisher;
            if publisher.user_id == owner && publisher.bot_id.is_none() {
                return Ok(());
            }
            let grants: BTreeMap<String, RoutineGrant> = self
                .store
                .live_grants(&version.document_id)
                .await?
                .into_iter()
                .map(|grant| (grant.name.clone(), grant))
                .collect();
            let waiting: Vec<String> = changed
                .into_iter()
                .filter(|(name, declared)| {
                    grants
                        .get(*name)
                        .is_none_or(|grant| !grant.serves(declared))
                })
                .map(|(name, _)| name.clone())
                .collect();
            tracing::Span::current().record("waiting", waiting.len());
            if !waiting.is_empty() {
                // The owner's own agent is not someone else: naming the owner
                // as the sender would keep the notice from them.
                let actor = (publisher.user_id != owner).then_some(&publisher.user_id);
                self.notices
                    .waiting(
                        &owner,
                        actor,
                        &version.document_id,
                        &document.name,
                        &waiting,
                    )
                    .await;
            }
            Ok(())
        };
        if let Err(error) = result.await {
            tracing::warn!(error = %error, "could not tell the owner a refresh waits");
        }
    }
}
