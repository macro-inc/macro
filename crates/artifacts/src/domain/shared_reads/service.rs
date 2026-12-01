//! The shared-read use cases, the refresher and the database-change hooks.

#[cfg(test)]
mod test;

use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{DateTime, Utc};
use entity_access::domain::models::{EntityAccessAuth, EntityAccessReceipt};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::{OwnerAccessLevel, ViewAccessLevel};
use tracing::field::Empty;
use uuid::Uuid;

use crate::domain::error::ArtifactError;
use crate::domain::models::{ArtifactVersion, Declares};
use crate::domain::ports::{
    ArtifactDocument, ArtifactDocuments, ArtifactPolicies, ArtifactVersions, VersionSaved,
};
use crate::domain::shared_reads::api::{SharedReadMaintenance, SharedReadReader, SharedReadsApi};
use crate::domain::shared_reads::models::{
    AnswerTooLarge, ExposingArtifact, Exposure, GrantConfig, MAX_ANSWER_BYTES, Person, QueryRun,
    REFRESH_INTERVAL, REFRESH_LEASE, REFRESH_RETRY, RevokeReason, ServedRead, SharedReadGrant,
    SharedReadPreview, SharedReadState, SharedReadStatus, SharedReadsOverview, StoredAnswer,
};
use crate::domain::shared_reads::ports::{
    SharedQueries, SharedReadNotices, SharedReadPeople, SharedReadStore,
};

/// Shared reads over their ports.
pub struct SharedReadsService<Store, Versions, Documents, Queries, People, Notices, Policies> {
    store: Store,
    versions: Versions,
    documents: Documents,
    queries: Queries,
    people: People,
    notices: Notices,
    policies: Policies,
}

/// What one refresh did, for its span and the refresher's tally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshOutcome {
    /// The answer was re-run and stored.
    Refreshed,
    /// A frozen read's approver still has access; nothing was re-run.
    Checked,
    /// A kept-up-to-date read whose artifact's public page serves, and whose
    /// owner did not choose to keep it current there: its approver still has
    /// access, and its rows stay as they were.
    Held,
    /// The grant stopped.
    Stopped(RevokeReason),
    /// It failed and will be tried again.
    Deferred,
    /// The answer grew past `MAX_ANSWER_BYTES`: the one stored before keeps
    /// serving, and it is tried again on the usual schedule. How many bytes
    /// it was as JSON.
    TooLarge(usize),
}

impl From<AnswerTooLarge> for ArtifactError {
    fn from(error: AnswerTooLarge) -> Self {
        ArtifactError::SharedReadTooLarge {
            bytes: error.bytes,
            limit: MAX_ANSWER_BYTES,
        }
    }
}

impl<Store, Versions, Documents, Queries, People, Notices, Policies>
    SharedReadsService<Store, Versions, Documents, Queries, People, Notices, Policies>
where
    Store: SharedReadStore,
    Versions: ArtifactVersions,
    Documents: ArtifactDocuments,
    Queries: SharedQueries,
    People: SharedReadPeople,
    Notices: SharedReadNotices,
    Policies: ArtifactPolicies,
{
    /// The service over its adapters.
    pub fn new(
        store: Store,
        versions: Versions,
        documents: Documents,
        queries: Queries,
        people: People,
        notices: Notices,
        policies: Policies,
    ) -> Self {
        Self {
            store,
            versions,
            documents,
            queries,
            people,
            notices,
            policies,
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

    async fn person(&self, user: &MacroUserIdStr<'static>) -> Result<Person, ArtifactError> {
        Ok(Person {
            user_id: user.clone(),
            name: self.people.name(user).await?,
        })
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

    /// The query `name` declares now, checked against what the owner saw.
    async fn declared_query(&self, document_id: &str, name: &str) -> Result<Uuid, ArtifactError> {
        self.declares(document_id)
            .await?
            .shared
            .get(name)
            .map(|declaration| declaration.saved_query)
            .ok_or_else(|| ArtifactError::SharedReadNotShared(name.to_owned()))
    }

    /// The database the owner would share `query` from, which they must own.
    async fn owned_target(
        &self,
        owner: &MacroUserIdStr<'static>,
        query: Uuid,
    ) -> Result<crate::domain::shared_reads::models::QueryTarget, ArtifactError> {
        let target = self
            .queries
            .target(owner, query)
            .await?
            .ok_or(ArtifactError::QueryUnavailable)?;
        if !self
            .queries
            .owns_database(owner, target.database_id)
            .await?
        {
            return Err(ArtifactError::DatabaseNotOwned);
        }
        Ok(target)
    }

    async fn run_as(
        &self,
        user: &MacroUserIdStr<'static>,
        query: Uuid,
    ) -> Result<crate::domain::shared_reads::models::Answer, ArtifactError> {
        match self.queries.run(user, query).await? {
            QueryRun::Answered(answer) => Ok(answer.within_limit()?),
            QueryRun::NoAccess => Err(ArtifactError::QueryUnavailable),
        }
    }

    /// Who gains a read of `database_id`: of the people who can open the
    /// artifact, those who cannot open the database.
    async fn exposure(
        &self,
        document_id: &str,
        database_id: Uuid,
    ) -> Result<Exposure, ArtifactError> {
        let audience = self.people.artifact_audience(document_id).await?;
        let database: HashSet<String> = self
            .people
            .database_audience(database_id)
            .await?
            .into_iter()
            .collect();
        let audience: BTreeSet<String> = audience.into_iter().collect();
        Ok(Exposure {
            cannot_open: audience
                .iter()
                .filter(|user| !database.contains(*user))
                .count() as u64,
            audience: audience.len() as u64,
        })
    }

    /// One read's state, from what the current version declares and its
    /// live grant.
    async fn state(
        &self,
        name: &str,
        declared: Option<Uuid>,
        grant: Option<SharedReadGrant>,
    ) -> Result<SharedReadState, ArtifactError> {
        let status = match (&grant, declared) {
            (None, _) => SharedReadStatus::Waiting,
            (Some(_), None) => SharedReadStatus::Undeclared,
            (Some(grant), Some(declared)) if grant.saved_query == declared => {
                SharedReadStatus::Approved
            }
            (Some(_), Some(_)) => SharedReadStatus::Changed,
        };
        let (database_name, stored) = match &grant {
            Some(grant) => (
                self.queries.database_name(grant.database_id).await?,
                self.store.answer(grant.id).await?,
            ),
            None => (None, None),
        };
        Ok(SharedReadState {
            name: name.to_owned(),
            status,
            declared_query: declared,
            database_name,
            row_count: stored.as_ref().map(|stored| stored.answer.row_count),
            refreshed_at: stored.map(|stored| stored.refreshed_at),
            grant,
        })
    }

    /// Re-run (or, for a frozen read, re-check) one grant as its approver,
    /// stopping it when they lost access or left their team.
    #[tracing::instrument(
        name = "artifact.shared_read.refresh",
        skip_all,
        fields(
            document_id = %grant.document_id,
            grant_id = %grant.id,
            database_id = %grant.database_id,
            frozen = grant.config.frozen,
            outcome = Empty,
            row_count = Empty,
        )
    )]
    pub async fn refresh_grant(
        &self,
        grant: &SharedReadGrant,
        now: DateTime<Utc>,
    ) -> RefreshOutcome {
        let outcome = match self.try_refresh(grant, now, false).await {
            Ok(outcome) => outcome,
            Err(error) => {
                tracing::warn!(error = %error, "shared read refresh failed; trying again later");
                match self
                    .store
                    .defer_refresh(grant.id, now + REFRESH_RETRY)
                    .await
                {
                    Ok(()) => {}
                    Err(error) => tracing::error!(error = %error, "could not defer a shared read"),
                }
                RefreshOutcome::Deferred
            }
        };
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        outcome
    }

    /// Whether `grant` holds its rows now: kept up to date, but its
    /// artifact's public page serves and its owner did not choose to keep it
    /// current there.
    async fn held_on_public_link(&self, grant: &SharedReadGrant) -> Result<bool, ArtifactError> {
        if grant.config.frozen || grant.config.current_on_public_link {
            return Ok(false);
        }
        Ok(self
            .policies
            .public_link(&grant.document_id)
            .await?
            .is_some_and(|facts| facts.serves()))
    }

    /// `owner_asked` re-runs a kept-up-to-date read even while a public link
    /// holds its rows: the owner chose to share today's rows.
    async fn try_refresh(
        &self,
        grant: &SharedReadGrant,
        now: DateTime<Utc>,
        owner_asked: bool,
    ) -> Result<RefreshOutcome, ArtifactError> {
        if let Some(team_id) = grant.team_id
            && self.people.team_of(&grant.approved_by).await? != Some(team_id)
        {
            self.store
                .revoke(grant.id, RevokeReason::LeftTeam, now)
                .await?;
            return Ok(RefreshOutcome::Stopped(RevokeReason::LeftTeam));
        }
        let held = !owner_asked && self.held_on_public_link(grant).await?;
        if grant.config.frozen || held {
            if self
                .queries
                .target(&grant.approved_by, grant.saved_query)
                .await?
                .is_none()
            {
                self.store
                    .revoke(grant.id, RevokeReason::AccessLost, now)
                    .await?;
                return Ok(RefreshOutcome::Stopped(RevokeReason::AccessLost));
            }
            self.store
                .defer_refresh(grant.id, now + REFRESH_INTERVAL)
                .await?;
            return Ok(if held {
                RefreshOutcome::Held
            } else {
                RefreshOutcome::Checked
            });
        }
        match self
            .queries
            .run(&grant.approved_by, grant.saved_query)
            .await?
        {
            QueryRun::NoAccess => {
                self.store
                    .revoke(grant.id, RevokeReason::AccessLost, now)
                    .await?;
                Ok(RefreshOutcome::Stopped(RevokeReason::AccessLost))
            }
            QueryRun::Answered(answer) => {
                tracing::Span::current().record("row_count", answer.row_count);
                let answer = match answer.within_limit() {
                    Ok(answer) => answer,
                    Err(AnswerTooLarge { bytes }) => {
                        tracing::warn!(
                            bytes,
                            limit = MAX_ANSWER_BYTES,
                            "a shared read's answer is too large to store; keeping the last one"
                        );
                        self.store
                            .defer_refresh(grant.id, now + REFRESH_INTERVAL)
                            .await?;
                        return Ok(RefreshOutcome::TooLarge(bytes));
                    }
                };
                let stored = StoredAnswer {
                    answer,
                    refreshed_at: now,
                };
                self.store
                    .store_refresh(grant.id, &stored, now + REFRESH_INTERVAL)
                    .await?;
                Ok(RefreshOutcome::Refreshed)
            }
        }
    }
}

impl<Store, Versions, Documents, Queries, People, Notices, Policies> SharedReadMaintenance
    for SharedReadsService<Store, Versions, Documents, Queries, People, Notices, Policies>
where
    Store: SharedReadStore,
    Versions: ArtifactVersions,
    Documents: ArtifactDocuments,
    Queries: SharedQueries,
    People: SharedReadPeople,
    Notices: SharedReadNotices,
    Policies: ArtifactPolicies,
{
    /// Refresh up to `limit` reads that are due, leasing each so replicas
    /// never run one twice at once. How many were taken.
    #[tracing::instrument(name = "artifact.shared_read.refresh_due", skip_all, fields(claimed = Empty), err)]
    async fn refresh_due(&self, now: DateTime<Utc>, limit: i64) -> Result<usize, ArtifactError> {
        let due = self
            .store
            .claim_due(now, now + REFRESH_LEASE, limit)
            .await?;
        tracing::Span::current().record("claimed", due.len());
        for grant in &due {
            self.refresh_grant(grant, now).await;
        }
        Ok(due.len())
    }

    /// The database's rows or schema changed: its kept-up-to-date reads are
    /// due now.
    #[tracing::instrument(name = "artifact.shared_read.database_changed", skip(self, now), fields(due = Empty), err)]
    async fn database_changed(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<u64, ArtifactError> {
        let due = self.store.database_changed(database_id, now).await?;
        tracing::Span::current().record("due", due);
        Ok(due)
    }

    /// The database is gone: every read of it stops.
    #[tracing::instrument(name = "artifact.shared_read.database_deleted", skip(self, now), fields(stopped = Empty), err)]
    async fn database_deleted(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<u64, ArtifactError> {
        let stopped = self.store.database_deleted(database_id, now).await?;
        tracing::Span::current().record("stopped", stopped);
        Ok(stopped)
    }
}

impl<Store, Versions, Documents, Queries, People, Notices, Policies> SharedReadsApi
    for SharedReadsService<Store, Versions, Documents, Queries, People, Notices, Policies>
where
    Store: SharedReadStore,
    Versions: ArtifactVersions,
    Documents: ArtifactDocuments,
    Queries: SharedQueries,
    People: SharedReadPeople,
    Notices: SharedReadNotices,
    Policies: ArtifactPolicies,
{
    #[tracing::instrument(
        name = "artifact.shared_read.overview",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, reads = Empty),
        err
    )]
    async fn overview(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<SharedReadsOverview, ArtifactError> {
        let document = self.document(&receipt.entity().entity_id).await?;
        let declares = self.declares(&document.document_id).await?;
        let mut grants: BTreeMap<String, SharedReadGrant> = self
            .store
            .live_grants(&document.document_id)
            .await?
            .into_iter()
            .map(|grant| (grant.name.clone(), grant))
            .collect();
        let names: BTreeSet<String> = declares
            .shared
            .keys()
            .chain(grants.keys())
            .cloned()
            .collect();
        let mut reads = Vec::with_capacity(names.len());
        for name in names {
            let declared = declares.shared.get(&name).map(|read| read.saved_query);
            let grant = grants.remove(&name);
            reads.push(self.state(&name, declared, grant).await?);
        }
        tracing::Span::current().record("reads", reads.len());

        let owner = match &document.owner {
            Some(owner) => Some(self.person(owner).await?),
            None => None,
        };
        let caller_is_owner = matches!(
            receipt.auth(),
            EntityAccessAuth::Authenticated(caller) if document.owner.as_ref() == Some(caller)
        );
        Ok(SharedReadsOverview {
            owner,
            caller_is_owner,
            audience: self
                .people
                .artifact_audience(&document.document_id)
                .await?
                .len() as u64,
            reads,
        })
    }

    #[tracing::instrument(
        name = "artifact.shared_read.preview",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, name, row_count = Empty),
        err
    )]
    async fn preview(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
    ) -> Result<SharedReadPreview, ArtifactError> {
        let (document, owner) = self.owned(receipt).await?;
        let saved_query = self.declared_query(&document.document_id, name).await?;
        let target = self.owned_target(&owner, saved_query).await?;
        let answer = self.run_as(&owner, saved_query).await?;
        tracing::Span::current().record("row_count", answer.row_count);
        Ok(SharedReadPreview {
            name: name.to_owned(),
            saved_query,
            exposure: self
                .exposure(&document.document_id, target.database_id)
                .await?,
            database_name: target.database_name,
            answer,
        })
    }

    #[tracing::instrument(
        name = "artifact.shared_read.approve",
        skip_all,
        fields(
            document_id = %receipt.entity().entity_id,
            name,
            frozen = config.frozen,
            current_on_public_link = config.current_on_public_link,
            grant_id = Empty,
            row_count = Empty,
        ),
        err
    )]
    async fn approve(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
        saved_query: Uuid,
        config: GrantConfig,
        now: DateTime<Utc>,
    ) -> Result<SharedReadState, ArtifactError> {
        // A frozen read is never re-run, so keeping it current means nothing.
        let config = GrantConfig {
            current_on_public_link: config.current_on_public_link && !config.frozen,
            ..config
        };
        let (document, owner) = self.owned(receipt).await?;
        if self.declared_query(&document.document_id, name).await? != saved_query {
            return Err(ArtifactError::DeclarationChanged(name.to_owned()));
        }
        let target = self.owned_target(&owner, saved_query).await?;
        let answer = self.run_as(&owner, saved_query).await?;

        let grant = SharedReadGrant {
            id: Uuid::now_v7(),
            document_id: document.document_id.clone(),
            name: name.to_owned(),
            saved_query,
            database_id: target.database_id,
            config,
            team_id: self.people.team_of(&owner).await?,
            approved_by: owner,
            approved_at: now,
        };
        let span = tracing::Span::current();
        span.record("grant_id", tracing::field::display(grant.id));
        span.record("row_count", answer.row_count);
        // A frozen read is never re-run, but its approver's access is still
        // checked on the schedule, so it stops when theirs does.
        self.store
            .approve(
                &grant,
                &StoredAnswer {
                    answer,
                    refreshed_at: now,
                },
                Some(now + REFRESH_INTERVAL),
            )
            .await?;
        self.state(name, Some(saved_query), Some(grant)).await
    }

    #[tracing::instrument(
        name = "artifact.shared_read.revoke",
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
            .ok_or_else(|| ArtifactError::SharedReadNotShared(name.to_owned()))?;
        tracing::Span::current().record("grant_id", tracing::field::display(grant.id));
        self.store
            .revoke(grant.id, RevokeReason::Revoked, now)
            .await?;
        Ok(())
    }

    #[tracing::instrument(
        name = "artifact.shared_read.refresh_now",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, name),
        err
    )]
    async fn refresh(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
        now: DateTime<Utc>,
    ) -> Result<SharedReadState, ArtifactError> {
        let (document, _) = self.owned(receipt).await?;
        let grant = self
            .store
            .live_grant(&document.document_id, name)
            .await?
            .ok_or_else(|| ArtifactError::SharedReadNotShared(name.to_owned()))?;
        if grant.config.frozen {
            return Err(ArtifactError::InvalidPage(format!(
                "{name:?} is frozen; approve it again to share today's rows"
            )));
        }
        match self.try_refresh(&grant, now, true).await? {
            RefreshOutcome::Stopped(_) => Err(ArtifactError::QueryUnavailable),
            RefreshOutcome::TooLarge(bytes) => Err(AnswerTooLarge { bytes }.into()),
            _ => {
                let declared = self
                    .declares(&document.document_id)
                    .await?
                    .shared
                    .get(name)
                    .map(|read| read.saved_query);
                self.state(name, declared, Some(grant)).await
            }
        }
    }

    #[tracing::instrument(
        name = "artifact.shared_read.serve",
        skip_all,
        fields(
            document_id = %reader.document_id(),
            name,
            visitor = matches!(reader, SharedReadReader::Visitor(_)),
            grant_id = Empty,
            row_count = Empty,
        ),
        err
    )]
    async fn serve(
        &self,
        reader: SharedReadReader<'_>,
        name: &str,
    ) -> Result<ServedRead, ArtifactError> {
        let document_id = reader.document_id();
        let Some(grant) = self.store.live_grant(document_id, name).await? else {
            if self.declares(document_id).await?.shared.contains_key(name) {
                let owner = match self.document(document_id).await?.owner {
                    Some(owner) => Some(self.people.name(&owner).await?),
                    None => None,
                };
                return Err(ArtifactError::SharedReadWaiting {
                    name: name.to_owned(),
                    owner,
                });
            }
            return Err(ArtifactError::SharedReadNotShared(name.to_owned()));
        };
        let stored = self
            .store
            .answer(grant.id)
            .await?
            .ok_or_else(|| ArtifactError::SharedReadNotShared(name.to_owned()))?;
        let span = tracing::Span::current();
        span.record("grant_id", tracing::field::display(grant.id));
        span.record("row_count", stored.answer.row_count);
        Ok(ServedRead {
            shared_by: self.person(&grant.approved_by).await?,
            refreshed_at: stored.refreshed_at,
            frozen: grant.config.frozen,
            answer: stored.answer,
        })
    }

    #[tracing::instrument(name = "artifact.shared_read.exposing", skip(self, user), err)]
    async fn exposing(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
    ) -> Result<Vec<ExposingArtifact>, ArtifactError> {
        if !self.queries.can_view_database(user, database_id).await? {
            return Err(ArtifactError::NotFound);
        }
        self.store.exposing(database_id).await
    }
}

/// When someone other than the owner, or an agent acting for them, adds or
/// changes a declared read that no live grant already serves as declared,
/// the owner is told it waits for them.
impl<Store, Versions, Documents, Queries, People, Notices, Policies> VersionSaved
    for SharedReadsService<Store, Versions, Documents, Queries, People, Notices, Policies>
where
    Store: SharedReadStore,
    Versions: ArtifactVersions,
    Documents: ArtifactDocuments,
    Queries: SharedQueries,
    People: SharedReadPeople,
    Notices: SharedReadNotices,
    Policies: ArtifactPolicies,
{
    #[tracing::instrument(
        name = "artifact.shared_read.version_saved",
        skip_all,
        fields(document_id = %version.document_id, version = version.number, waiting = Empty)
    )]
    async fn saved(&self, base: Option<&ArtifactVersion>, version: &ArtifactVersion) {
        let changed: Vec<(&String, Uuid)> = version
            .declares
            .shared
            .iter()
            .filter(|(name, read)| {
                base.and_then(|base| base.declares.shared.get(*name))
                    .is_none_or(|before| before.saved_query != read.saved_query)
            })
            .map(|(name, read)| (name, read.saved_query))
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
            let grants: BTreeMap<String, Uuid> = self
                .store
                .live_grants(&version.document_id)
                .await?
                .into_iter()
                .map(|grant| (grant.name, grant.saved_query))
                .collect();
            let waiting: Vec<String> = changed
                .into_iter()
                .filter(|(name, query)| grants.get(*name) != Some(query))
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
            tracing::warn!(error = %error, "could not tell the owner a shared read waits");
        }
    }
}
