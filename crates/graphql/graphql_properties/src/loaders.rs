use std::{collections::HashMap, sync::Arc};

use async_graphql::dataloader::{DataLoader, HashMapCache, Loader};
use entity_access_core::ports::EntityAccessService;
use futures::{StreamExt, stream};
use macro_user_id::user_id::MacroUserIdStr;
use properties_core::model::TagSet;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use properties_types::service::{
    property_definition::PropertyDefinition,
    property_definition_with_options::PropertyDefinitionWithOptions,
    property_option::PropertyOption,
};
use rootcause::markers::{Cloneable, Dynamic};
use tracing::Instrument;
use uuid::Uuid;
use {
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::ViewAccessLevel,
};

use crate::definitions::GraphqlPropertyDefinitionScope;

/// Whether the canonical entity type supports property targets.
fn is_property_target(entity_type: entity_kind::EntityType) -> bool {
    use entity_kind::EntityType;
    matches!(
        entity_type,
        EntityType::Document
            | EntityType::EmailThread
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::Call
            | EntityType::Chat
            | EntityType::Channel
            | EntityType::Project
            | EntityType::Initiative
            | EntityType::DatabaseRow
            | EntityType::User
    )
}

/// The user owner and system flag a definition scope lists.
fn scope_owners<'a>(
    user_id: &'a MacroUserIdStr<'static>,
    scope: GraphqlPropertyDefinitionScope,
) -> (Option<&'a MacroUserIdStr<'static>>, bool) {
    match scope {
        GraphqlPropertyDefinitionScope::User => (Some(user_id), false),
        GraphqlPropertyDefinitionScope::Team => (None, false),
        GraphqlPropertyDefinitionScope::System => (None, true),
        GraphqlPropertyDefinitionScope::All => (Some(user_id), true),
    }
}

/// Reader used by GraphQL property edges.
pub trait EntityPropertyReader: Send + Sync + 'static {
    /// List definitions visible to the authenticated caller in the requested scope.
    fn get_definitions(
        &self,
        user_id: &MacroUserIdStr<'static>,
        scope: GraphqlPropertyDefinitionScope,
        for_entity_type: Option<properties_types::EntityType>,
    ) -> impl Future<Output = Result<Vec<PropertyDefinition>, rootcause::Report>> + Send;

    /// List the same definitions as [`Self::get_definitions`], each with its
    /// select options, in one read.
    fn get_definitions_with_options(
        &self,
        user_id: &MacroUserIdStr<'static>,
        scope: GraphqlPropertyDefinitionScope,
        for_entity_type: Option<properties_types::EntityType>,
    ) -> impl Future<Output = Result<Vec<PropertyDefinitionWithOptions>, rootcause::Report>> + Send;

    /// Read options after the properties service verifies definition visibility.
    fn get_options(
        &self,
        user_id: &MacroUserIdStr<'static>,
        property_definition_ids: &[Uuid],
    ) -> impl Future<Output = Result<HashMap<Uuid, Vec<PropertyOption>>, rootcause::Report>> + Send;

    /// List the caller's tag sets: their personal set, plus their team's set
    /// when they are on a team, provisioned or not.
    fn get_tag_sets(
        &self,
        user_id: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<Vec<TagSet>, rootcause::Report>> + Send;

    /// Load properties for the requested entity keys on behalf of the given
    /// user. Entities the user cannot view yield an empty property list.
    fn get_properties(
        &self,
        user_id: &MacroUserIdStr<'static>,
        keys: &[entity_kind::Entity<'static>],
    ) -> impl Future<
        Output = Result<
            HashMap<entity_kind::Entity<'static>, Vec<EntityPropertyWithDefinition>>,
            rootcause::Report,
        >,
    > + Send;
}

/// Property reader used by schema-only GraphQL construction.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoOpEntityPropertyReader;

impl EntityPropertyReader for NoOpEntityPropertyReader {
    async fn get_definitions(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _scope: GraphqlPropertyDefinitionScope,
        _for_entity_type: Option<properties_types::EntityType>,
    ) -> Result<Vec<PropertyDefinition>, rootcause::Report> {
        Err(rootcause::report!("property reader is not configured"))
    }

    async fn get_definitions_with_options(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _scope: GraphqlPropertyDefinitionScope,
        _for_entity_type: Option<properties_types::EntityType>,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, rootcause::Report> {
        Err(rootcause::report!("property reader is not configured"))
    }

    async fn get_options(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _property_definition_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<PropertyOption>>, rootcause::Report> {
        Err(rootcause::report!("property reader is not configured"))
    }

    async fn get_tag_sets(
        &self,
        _user_id: &MacroUserIdStr<'static>,
    ) -> Result<Vec<TagSet>, rootcause::Report> {
        Err(rootcause::report!("property reader is not configured"))
    }

    async fn get_properties(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        keys: &[entity_kind::Entity<'static>],
    ) -> Result<
        HashMap<entity_kind::Entity<'static>, Vec<EntityPropertyWithDefinition>>,
        rootcause::Report,
    > {
        Ok(keys.iter().cloned().map(|key| (key, Vec::new())).collect())
    }
}

/// Hydrates live entity-property column values onto already-authorized
/// `DATABASE_ROW` property lists on behalf of the requesting user.
pub trait DatabaseRowPropertyHydrator: Send + Sync + 'static {
    /// Inject visible, access-checked entity-property values keyed by row id.
    fn hydrate_database_rows<'a>(
        &'a self,
        user_id: &'a MacroUserIdStr<'static>,
        rows: &'a mut HashMap<Uuid, Vec<EntityPropertyWithDefinition>>,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), rootcause::Report>> + Send + 'a>>;
}

/// GraphQL property reader backed by the properties domain service and the
/// canonical entity access service.
pub struct PropertiesEntityPropertyReader<P, A> {
    /// Domain service used to load properties.
    properties_service: Arc<P>,
    /// Access service used to authorize each requested entity.
    entity_access_service: Arc<A>,
    /// Optional hydrator that projects live entity-property column values onto database rows.
    database_row_hydrator: Option<Arc<dyn DatabaseRowPropertyHydrator>>,
}

impl<P, A> PropertiesEntityPropertyReader<P, A> {
    /// Create a property edge reader from the services supplied by the
    /// application composition root.
    pub fn new(properties_service: Arc<P>, entity_access_service: Arc<A>) -> Self {
        Self {
            properties_service,
            entity_access_service,
            database_row_hydrator: None,
        }
    }

    /// Attach a hydrator for live database entity-property columns.
    pub fn with_database_row_hydrator(
        mut self,
        hydrator: Arc<dyn DatabaseRowPropertyHydrator>,
    ) -> Self {
        self.database_row_hydrator = Some(hydrator);
        self
    }
}

/// Mint the caller's team membership proof from the canonical access service,
/// as the REST team extractor does; `None` when the caller has no team.
pub(crate) async fn caller_team_receipt<A: EntityAccessService>(
    entity_access_service: &A,
    user_id: &MacroUserIdStr<'static>,
) -> Result<Option<properties_core::service::TeamReceipt>, rootcause::Report> {
    let Some(team) = entity_access_service
        .get_user_team(user_id)
        .await
        .map_err(|err| rootcause::report!(err))?
    else {
        return Ok(None);
    };
    Ok(EntityAccessReceipt::try_new_authenticated_user(
        user_id.clone(),
        entity_access_core::models::Entity {
            entity_id: team.team_id.to_string(),
            entity_type: entity_kind::EntityType::Team,
        },
        EntityPermission::TeamRole { role: team.role },
    )
    .map(Some)
    .map_err(|err| rootcause::report!(err))?)
}

impl<P, A: EntityAccessService> PropertiesEntityPropertyReader<P, A> {
    /// Mint membership proof from the canonical access service for owner-scoped reads.
    async fn caller_team_receipt(
        &self,
        user_id: &MacroUserIdStr<'static>,
    ) -> Result<Option<properties_core::service::TeamReceipt>, rootcause::Report> {
        caller_team_receipt(self.entity_access_service.as_ref(), user_id).await
    }
    /// Team membership proof for definition scopes that include team definitions.
    async fn scope_team_receipt(
        &self,
        user_id: &MacroUserIdStr<'static>,
        scope: GraphqlPropertyDefinitionScope,
    ) -> Result<Option<properties_core::service::TeamReceipt>, rootcause::Report> {
        match scope {
            GraphqlPropertyDefinitionScope::Team | GraphqlPropertyDefinitionScope::All => {
                self.caller_team_receipt(user_id).await
            }
            GraphqlPropertyDefinitionScope::User | GraphqlPropertyDefinitionScope::System => {
                Ok(None)
            }
        }
    }

    /// Mint a view receipt per entity; entities the caller cannot view are
    /// skipped and keep their empty property list. Database rows, documents,
    /// and CRM and foreign records share access lookups; the rest are checked
    /// one at a time. A page of CRM records checked one at a time made a
    /// query and four spans per record, which pushed its trace past Tempo's
    /// per-trace limit.
    async fn view_receipts(
        &self,
        user_id: &MacroUserIdStr<'static>,
        keys: &[entity_kind::Entity<'static>],
    ) -> Vec<EntityAccessReceipt<ViewAccessLevel>> {
        let span = tracing::info_span!(
            "graphql_properties.authorize",
            entity_count = keys.len(),
            document_bulk_failed = tracing::field::Empty,
            record_bulk_failed = tracing::field::Empty,
        );
        async {
            let mut row_ids = Vec::new();
            let mut document_keys = Vec::new();
            let mut record_keys = Vec::new();
            let mut other_keys = Vec::new();
            for key in keys {
                match key.entity_type {
                    entity_kind::EntityType::DatabaseRow => {
                        row_ids.push(key.entity_id.to_string());
                    }
                    entity_kind::EntityType::Document => document_keys.push(key.clone()),
                    entity_kind::EntityType::CrmCompany
                    | entity_kind::EntityType::CrmContact
                    | entity_kind::EntityType::ForeignEntity
                        if is_property_target(key.entity_type) =>
                    {
                        record_keys.push(key.clone());
                    }
                    _ => other_keys.push(key.clone()),
                }
            }
            let document_ids = document_keys
                .iter()
                .map(|key| key.entity_id.to_string())
                .collect::<Vec<_>>();
            let mut receipts = self
                .entity_access_service
                .generate_database_row_view_access_receipts(user_id, &row_ids)
                .await
                .into_values()
                .filter_map(Result::ok)
                .collect::<Vec<_>>();
            match self
                .entity_access_service
                .generate_document_view_access_receipts(user_id, &document_ids)
                .await
            {
                Ok(document_receipts) => {
                    tracing::Span::current().record("document_bulk_failed", false);
                    receipts.extend(document_receipts.into_values());
                }
                // One failed lookup must not cost every document its
                // properties: check those documents one at a time instead.
                Err(error) => {
                    tracing::Span::current().record("document_bulk_failed", true);
                    tracing::warn!(
                        document_count = document_ids.len(),
                        error = ?error,
                        "document access lookup failed, checking documents one at a time"
                    );
                    other_keys.append(&mut document_keys);
                }
            }
            if !record_keys.is_empty() {
                let records = record_keys
                    .iter()
                    .map(|key| (key.entity_type, key.entity_id.to_string()))
                    .collect::<Vec<_>>();
                match self
                    .entity_access_service
                    .generate_record_view_access_receipts(user_id, &records)
                    .await
                {
                    Ok(record_receipts) => {
                        tracing::Span::current().record("record_bulk_failed", false);
                        receipts.extend(record_receipts.into_values());
                    }
                    // As for documents: one failed lookup must not cost every
                    // record its properties.
                    Err(error) => {
                        tracing::Span::current().record("record_bulk_failed", true);
                        tracing::warn!(
                            record_count = records.len(),
                            error = ?error,
                            "record access lookup failed, checking records one at a time"
                        );
                        other_keys.append(&mut record_keys);
                    }
                }
            }
            receipts.extend(
                load_view_receipts(&other_keys, |key| {
                    self.entity_access_service
                        .generate_entity_access_receipt::<ViewAccessLevel>(
                            user_id,
                            None,
                            &key.entity_id,
                            key.entity_type,
                        )
                })
                .await,
            );
            receipts
        }
        .instrument(span)
        .await
    }
}

impl<P, A> EntityPropertyReader for PropertiesEntityPropertyReader<P, A>
where
    P: properties_core::PropertiesService,
    A: EntityAccessService,
{
    async fn get_definitions(
        &self,
        user_id: &MacroUserIdStr<'static>,
        scope: GraphqlPropertyDefinitionScope,
        for_entity_type: Option<properties_types::EntityType>,
    ) -> Result<Vec<PropertyDefinition>, rootcause::Report> {
        let team = self.scope_team_receipt(user_id, scope).await?;
        let (user, include_system) = scope_owners(user_id, scope);
        Ok(self
            .properties_service
            .list_property_definitions(team.as_ref(), user, include_system, for_entity_type)
            .await
            .map_err(|err| rootcause::report!(err))?)
    }

    async fn get_definitions_with_options(
        &self,
        user_id: &MacroUserIdStr<'static>,
        scope: GraphqlPropertyDefinitionScope,
        for_entity_type: Option<properties_types::EntityType>,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, rootcause::Report> {
        let team = self.scope_team_receipt(user_id, scope).await?;
        let (user, include_system) = scope_owners(user_id, scope);
        Ok(self
            .properties_service
            .list_property_definitions_with_options(
                team.as_ref(),
                user,
                include_system,
                for_entity_type,
            )
            .await
            .map_err(|err| rootcause::report!(err))?)
    }

    async fn get_options(
        &self,
        user_id: &MacroUserIdStr<'static>,
        property_definition_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, Vec<PropertyOption>>, rootcause::Report> {
        let team = self.caller_team_receipt(user_id).await?;
        Ok(self
            .properties_service
            .get_property_options_batch(property_definition_ids, user_id, team.as_ref())
            .await
            .map_err(|err| rootcause::report!(err))?)
    }

    async fn get_tag_sets(
        &self,
        user_id: &MacroUserIdStr<'static>,
    ) -> Result<Vec<TagSet>, rootcause::Report> {
        let team = self.caller_team_receipt(user_id).await?;
        Ok(self
            .properties_service
            .list_tag_sets(user_id, team.as_ref())
            .await
            .map_err(|err| rootcause::report!(err))?)
    }

    #[tracing::instrument(skip_all, fields(entity_count = keys.len()), err)]
    async fn get_properties(
        &self,
        user_id: &MacroUserIdStr<'static>,
        keys: &[entity_kind::Entity<'static>],
    ) -> Result<
        HashMap<entity_kind::Entity<'static>, Vec<EntityPropertyWithDefinition>>,
        rootcause::Report,
    > {
        let mut result = keys
            .iter()
            .cloned()
            .map(|key| (key, Vec::new()))
            .collect::<HashMap<_, _>>();

        let receipts = self.view_receipts(user_id, keys).await;

        if receipts.is_empty() {
            return Ok(result);
        }

        let properties_by_entity = self
            .properties_service
            .get_bulk_entity_properties(&receipts, Vec::new())
            .instrument(tracing::info_span!(
                "graphql_properties.hydrate",
                entity_count = receipts.len()
            ))
            .await
            .map_err(|err| rootcause::report!(err))?;

        // Merge back under the original canonical loader keys.
        for key in keys {
            if !is_property_target(key.entity_type) {
                continue;
            }
            let batch_key = properties_core::PropertyTargetKey {
                entity_id: key.entity_id.to_string(),
                entity_type: key.entity_type,
            };
            if let Some(properties) = properties_by_entity.get(&batch_key) {
                result.insert(key.clone(), properties.clone());
            }
        }

        if let Some(hydrator) = &self.database_row_hydrator {
            let mut row_keys: HashMap<Uuid, entity_kind::Entity<'static>> = HashMap::new();
            let mut row_props: HashMap<Uuid, Vec<EntityPropertyWithDefinition>> = HashMap::new();
            for receipt in &receipts {
                if receipt.entity().entity_type != entity_kind::EntityType::DatabaseRow {
                    continue;
                }
                let Ok(row_id) = Uuid::parse_str(&receipt.entity().entity_id) else {
                    continue;
                };
                let Some(key) = keys.iter().find(|candidate| {
                    candidate.entity_type == entity_kind::EntityType::DatabaseRow
                        && candidate.entity_id.as_ref() == receipt.entity().entity_id
                }) else {
                    continue;
                };
                let existing = result.remove(key).unwrap_or_default();
                row_keys.insert(row_id, key.clone());
                row_props.insert(row_id, existing);
            }
            if !row_props.is_empty() {
                hydrator
                    .hydrate_database_rows(user_id, &mut row_props)
                    .await?;
                for (row_id, properties) in row_props {
                    if let Some(key) = row_keys.remove(&row_id) {
                        result.insert(key, properties);
                    }
                }
            }
        }

        Ok(result)
    }
}

/// DataLoader for entity property edges.
pub struct EntityPropertiesLoader<R> {
    /// User on whose behalf properties are loaded.
    user_id: MacroUserIdStr<'static>,
    /// Property reader used to fulfill batches.
    reader: R,
}

impl<R> EntityPropertiesLoader<R> {
    /// Create a new entity properties DataLoader scoped to the requesting user.
    pub fn new(user_id: MacroUserIdStr<'static>, reader: R) -> Self {
        Self { user_id, reader }
    }
}

impl<R: EntityPropertyReader> EntityPropertiesLoader<R> {
    /// Load definitions using the same authenticated identity as property edges.
    pub(crate) async fn definitions(
        &self,
        scope: GraphqlPropertyDefinitionScope,
        for_entity_type: Option<properties_types::EntityType>,
    ) -> Result<Vec<PropertyDefinition>, rootcause::Report> {
        self.reader
            .get_definitions(&self.user_id, scope, for_entity_type)
            .await
    }

    /// Load definitions with their options in one read, for a selection that
    /// asks for both.
    pub(crate) async fn definitions_with_options(
        &self,
        scope: GraphqlPropertyDefinitionScope,
        for_entity_type: Option<properties_types::EntityType>,
    ) -> Result<Vec<PropertyDefinitionWithOptions>, rootcause::Report> {
        self.reader
            .get_definitions_with_options(&self.user_id, scope, for_entity_type)
            .await
    }

    /// Load tag sets using the same authenticated identity as property edges.
    pub(crate) async fn tag_sets(&self) -> Result<Vec<TagSet>, rootcause::Report> {
        self.reader.get_tag_sets(&self.user_id).await
    }
}

impl<R: EntityPropertyReader> Loader<Uuid> for EntityPropertiesLoader<R> {
    type Value = Vec<PropertyOption>;
    type Error = rootcause::Report<Dynamic, Cloneable>;

    async fn load(&self, keys: &[Uuid]) -> Result<HashMap<Uuid, Self::Value>, Self::Error> {
        self.reader
            .get_options(&self.user_id, keys)
            .await
            .map_err(|error| error.into_cloneable())
    }
}

impl<R> Loader<entity_kind::OwnedEntity> for EntityPropertiesLoader<R>
where
    R: EntityPropertyReader,
{
    type Value = Vec<EntityPropertyWithDefinition>;
    type Error = rootcause::Report<Dynamic, Cloneable>;

    async fn load(
        &self,
        keys: &[entity_kind::OwnedEntity],
    ) -> Result<HashMap<entity_kind::OwnedEntity, Self::Value>, Self::Error> {
        let entities = keys
            .iter()
            .map(|key| key.as_entity().clone())
            .collect::<Vec<_>>();
        let loaded = self
            .reader
            .get_properties(&self.user_id, &entities)
            .await
            .map_err(|error| error.into_cloneable())?;

        Ok(keys
            .iter()
            .cloned()
            .map(|key| {
                let properties = loaded.get(key.as_entity()).cloned().unwrap_or_default();
                (key, properties)
            })
            .collect())
    }
}

/// The request's property loader. It can cache, but its cache starts off: see
/// [`entity_properties_loader`].
pub type EntityPropertiesDataLoader<R> = DataLoader<EntityPropertiesLoader<R>, HashMapCache>;

/// Build a DataLoader for entity property edges scoped to the requesting user.
///
/// Its cache starts off: subscription connection data outlives one payload,
/// and a request may set a property between two reads. A query-only request
/// (a streamed sync page) turns it on with `enable_all_cache(true)` so a
/// page's prefetched properties serve its entities' fields.
pub fn entity_properties_loader<R>(
    user_id: MacroUserIdStr<'static>,
    reader: R,
) -> EntityPropertiesDataLoader<R>
where
    R: EntityPropertyReader,
{
    let loader = DataLoader::with_cache(
        EntityPropertiesLoader::new(user_id, reader),
        |future| tokio::spawn(future.in_current_span()),
        HashMapCache::default(),
    );
    loader.enable_all_cache(false);
    loader
}

/// Bound database pressure while independent property targets are authorized.
const PROPERTY_ACCESS_CONCURRENCY: usize = 16;

/// Mint a receipt for each supported target, retaining only authorized entities.
async fn load_view_receipts<'a, F>(
    keys: &'a [entity_kind::Entity<'static>],
    authorize: impl Fn(&'a entity_kind::Entity<'static>) -> F,
) -> Vec<EntityAccessReceipt<ViewAccessLevel>>
where
    F: Future<
        Output = Result<
            EntityAccessReceipt<ViewAccessLevel>,
            entity_access_core::models::AccessError,
        >,
    >,
{
    let checks = keys
        .iter()
        .filter(|key| is_property_target(key.entity_type))
        .map(|key| {
            let receipt = authorize(key);
            async move {
                match receipt.await {
                    Ok(receipt) => Some(receipt),
                    Err(error) => {
                        tracing::debug!(
                            entity_id = %key.entity_id,
                            entity_type = %key.entity_type,
                            error = ?error,
                            "user lacks view permission, skipping property edge"
                        );
                        None
                    }
                }
            }
        })
        .collect::<Vec<_>>();
    stream::iter(checks)
        .buffer_unordered(PROPERTY_ACCESS_CONCURRENCY)
        .filter_map(std::future::ready)
        .collect()
        .await
}

#[cfg(test)]
mod test;
