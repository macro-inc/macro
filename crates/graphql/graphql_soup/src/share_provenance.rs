//! How an entity reached the viewer, as an optional Soup edge batched per
//! request, so Drive's Shared with me view reads it with the page.

#[cfg(test)]
mod test;

use std::{any::TypeId, collections::HashMap, sync::Arc};

use async_graphql::{
    Context, Enum, ID, Request, ServerResult, SimpleObject,
    dataloader::{DataLoader, HashMapCache, Loader},
    extensions::{Extension, ExtensionContext, ExtensionFactory, NextPrepareRequest},
};
use async_trait::async_trait;
use entity_kind::{Entity, EntityType};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::markers::{Cloneable, Dynamic};
use tokio::sync::Semaphore;
use tracing::Instrument;
use uuid::Uuid;
use {
    entity_access_core::models::EntityShareProvenance,
    entity_access_core::models::MAX_SHARE_PROVENANCE_ENTITIES,
    entity_access_core::models::ShareProvenanceKind,
    entity_access_core::ports::EntityShareProvenanceLookup,
};

/// How an entity was shared with the authenticated viewer.
#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug)]
pub enum GraphqlShareProvenanceKind {
    /// Shared with the viewer by name.
    Direct,
    /// Shared in a direct-message conversation the viewer is in.
    Dm,
    /// Shared in a channel the viewer is in.
    Channel,
    /// Shared with a team the viewer belongs to.
    Team,
}

impl From<ShareProvenanceKind> for GraphqlShareProvenanceKind {
    fn from(kind: ShareProvenanceKind) -> Self {
        match kind {
            ShareProvenanceKind::Direct => Self::Direct,
            ShareProvenanceKind::Dm => Self::Dm,
            ShareProvenanceKind::Channel => Self::Channel,
            ShareProvenanceKind::Team => Self::Team,
        }
    }
}

/// The grant through which the viewer reaches an entity, the most direct
/// first: by name, then a direct message, a channel, a team. An embedded
/// value scoped to the viewer, with no `id` of its own.
#[derive(SimpleObject, Clone, Debug, PartialEq, Eq)]
pub struct GraphqlShareProvenance {
    /// How the entity was shared with the viewer.
    pub kind: GraphqlShareProvenanceKind,
    /// The channel it was shared in, for `DM` and `CHANNEL`.
    pub channel_id: Option<ID>,
    /// The channel's name, for a named `CHANNEL`.
    pub channel_name: Option<String>,
    /// The team it was shared with, for `TEAM`.
    pub team_id: Option<ID>,
    /// The team's name, for `TEAM`.
    pub team_name: Option<String>,
}

impl From<EntityShareProvenance> for GraphqlShareProvenance {
    fn from(entry: EntityShareProvenance) -> Self {
        Self {
            kind: entry.kind.into(),
            channel_id: entry.channel_id.map(|id| ID(id.to_string())),
            channel_name: entry.channel_name,
            team_id: entry.team_id.map(|id| ID(id.to_string())),
            team_name: entry.team_name,
        }
    }
}

/// Reads share provenance for a batch of entities. Object-safe (`async_trait`)
/// so the host can hand GraphQL one boxed reader without another schema
/// generic.
#[async_trait]
pub trait ShareProvenanceReader: Send + Sync {
    /// How each entity in `entities` reached `user_id`; entities the viewer
    /// holds no grant on are left out.
    async fn get_entities_share_provenance(
        &self,
        user_id: &MacroUserIdStr<'static>,
        entities: &[(Uuid, EntityType)],
    ) -> Result<Vec<EntityShareProvenance>, rootcause::Report>;
}

#[async_trait]
impl<L> ShareProvenanceReader for Arc<L>
where
    L: EntityShareProvenanceLookup,
{
    async fn get_entities_share_provenance(
        &self,
        user_id: &MacroUserIdStr<'static>,
        entities: &[(Uuid, EntityType)],
    ) -> Result<Vec<EntityShareProvenance>, rootcause::Report> {
        EntityShareProvenanceLookup::get_entities_share_provenance(&**self, &user_id.0, entities)
            .await
            .map_err(|error| rootcause::report!(error).into())
    }
}

/// A reader that finds no provenance, for SDL export and schema-only hosts.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoOpShareProvenanceReader;

#[async_trait]
impl ShareProvenanceReader for NoOpShareProvenanceReader {
    async fn get_entities_share_provenance(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _entities: &[(Uuid, EntityType)],
    ) -> Result<Vec<EntityShareProvenance>, rootcause::Report> {
        Ok(Vec::new())
    }
}

/// Loads share provenance for every entity a response selects it on, in
/// one lookup per batch.
pub struct ShareProvenanceLoader {
    /// The viewer whose shares are read.
    user_id: MacroUserIdStr<'static>,
    /// Where share provenance is read from.
    reader: Arc<dyn ShareProvenanceReader>,
    /// One lookup at a time per request: a response with more entities than
    /// one batch holds (every folder, several groups) runs its lookups in
    /// turn and holds one database connection, not one per batch. Closed when
    /// the request's loader is dropped, so batches still queued then skip
    /// their lookup.
    in_flight: Arc<Semaphore>,
}

impl Loader<(Uuid, EntityType)> for ShareProvenanceLoader {
    type Value = GraphqlShareProvenance;
    type Error = rootcause::Report<Dynamic, Cloneable>;

    async fn load(
        &self,
        keys: &[(Uuid, EntityType)],
    ) -> Result<HashMap<(Uuid, EntityType), Self::Value>, Self::Error> {
        let span = tracing::info_span!("soup.share_provenance.load", entity_count = keys.len());
        async {
            // `load_one` batches stop at the limit; `load_many` hands over
            // every key at once.
            let mut loaded = HashMap::with_capacity(keys.len());
            for chunk in keys.chunks(MAX_SHARE_PROVENANCE_ENTITIES) {
                let _permit =
                    self.in_flight.acquire().await.map_err(|error| {
                        rootcause::report!(error).into_dynamic().into_cloneable()
                    })?;
                let entries = self
                    .reader
                    .get_entities_share_provenance(&self.user_id, chunk)
                    .await
                    .map_err(|error| error.into_cloneable())?;
                loaded.extend(
                    entries
                        .into_iter()
                        .map(|entry| ((entry.entity_id, entry.entity_type), entry.into())),
                );
            }
            Ok(loaded)
        }
        .instrument(span)
        .await
    }
}

/// The per-request share provenance loader the `shareProvenance` edge reads.
///
/// Batches run as detached tasks, which outlive a response the client
/// abandoned. Dropping this loader, with the request that holds it, closes
/// the lookup queue, so those tasks stop at their next lookup instead of
/// running every remaining statement.
pub struct ShareProvenanceDataLoader {
    /// The batching loader the edge resolves through.
    loader: DataLoader<ShareProvenanceLoader, HashMapCache>,
    /// The lookup queue shared with the loader's batches; closed on drop.
    in_flight: Arc<Semaphore>,
}

impl std::ops::Deref for ShareProvenanceDataLoader {
    type Target = DataLoader<ShareProvenanceLoader, HashMapCache>;

    fn deref(&self) -> &Self::Target {
        &self.loader
    }
}

impl Drop for ShareProvenanceDataLoader {
    fn drop(&mut self) {
        self.in_flight.close();
    }
}

/// The viewer and reader a share provenance loader is built from.
///
/// A GraphQL WebSocket holds this in its session data instead of a loader:
/// [`ShareProvenancePerOperation`] builds each operation its own loader, so
/// cancelling one operation drops that operation's queued lookups and a
/// retry does not wait behind them.
#[derive(Clone)]
pub struct ShareProvenanceSource {
    /// The viewer whose shares are read.
    user_id: MacroUserIdStr<'static>,
    /// Where share provenance is read from.
    reader: Arc<dyn ShareProvenanceReader>,
}

impl ShareProvenanceSource {
    /// The source for `user_id`'s loaders.
    pub fn new(
        user_id: MacroUserIdStr<'static>,
        reader: impl ShareProvenanceReader + 'static,
    ) -> Self {
        Self {
            user_id,
            reader: Arc::new(reader),
        }
    }

    /// A new loader for one request or operation. Batches stop at the
    /// lookup's limit, so a long page takes several lookups rather than
    /// failing. Its cache starts off, as the permission loader's does:
    /// subscription data outlives one payload, and sharing can change
    /// between two reads.
    pub fn loader(&self) -> ShareProvenanceDataLoader {
        let in_flight = Arc::new(Semaphore::new(1));
        let loader = DataLoader::with_cache(
            ShareProvenanceLoader {
                user_id: self.user_id.clone(),
                reader: Arc::clone(&self.reader),
                in_flight: Arc::clone(&in_flight),
            },
            |batch| tokio::spawn(batch.in_current_span()),
            HashMapCache::default(),
        )
        .max_batch_size(MAX_SHARE_PROVENANCE_ENTITIES);
        loader.enable_all_cache(false);
        ShareProvenanceDataLoader { loader, in_flight }
    }
}

/// Build the viewer's share provenance loader for one request; see
/// [`ShareProvenanceSource::loader`].
pub fn share_provenance_loader(
    user_id: MacroUserIdStr<'static>,
    reader: impl ShareProvenanceReader + 'static,
) -> ShareProvenanceDataLoader {
    ShareProvenanceSource::new(user_id, reader).loader()
}

/// Schema extension that gives an operation without its own share
/// provenance loader one built from the session's [`ShareProvenanceSource`].
/// Operations over HTTP carry their loader in request data and pass through.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShareProvenancePerOperation;

impl ExtensionFactory for ShareProvenancePerOperation {
    fn create(&self) -> Arc<dyn Extension> {
        Arc::new(Self)
    }
}

#[async_trait]
impl Extension for ShareProvenancePerOperation {
    async fn prepare_request(
        &self,
        ctx: &ExtensionContext<'_>,
        mut request: Request,
        next: NextPrepareRequest<'_>,
    ) -> ServerResult<Request> {
        if !request
            .data
            .contains_key(&TypeId::of::<ShareProvenanceDataLoader>())
            && let Some(source) = ctx.data_opt::<ShareProvenanceSource>()
        {
            request.data.insert(source.loader());
        }
        next.run(ctx, request).await
    }
}

/// Resolve `shareProvenance` for one entity. Entities without a UUID id have
/// no grants to rank and resolve to `null` without a lookup.
pub async fn load_share_provenance(
    ctx: &Context<'_>,
    entity: &Entity<'static>,
) -> async_graphql::Result<Option<GraphqlShareProvenance>> {
    let Ok(entity_id) = Uuid::parse_str(&entity.entity_id) else {
        return Ok(None);
    };
    let loader = ctx.data::<ShareProvenanceDataLoader>()?;
    Ok(loader.load_one((entity_id, entity.entity_type)).await?)
}
