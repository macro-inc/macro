//! Vault metadata as GraphQL entities. Nothing here holds or reaches a
//! credential value, username, note, custom field, verification code or seed:
//! those stay on the REST disclosure routes.

use std::{collections::HashMap, sync::Arc};

use async_graphql::{Context, Enum, ID, Object, SimpleObject};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use passwords::domain::{
    agent::{
        AccessStatus, AgentAccessRequestState, AgentItemAccess, RequestStatus, UseBasis,
        credential::{CredentialScheme, CredentialUse},
        service::review::ReviewQuery,
    },
    models::{
        Actor, Folder, GranteeKind, ItemId, ItemKind, ItemQuery, Permission, TeamId, VaultItem,
    },
};
use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::{PasswordsGraphqlContext, agent_error, inputs::PasswordItemFilter, vault_error};

/// Item template.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "PasswordItemKind")]
pub enum GraphqlPasswordItemKind {
    /// Website or application login.
    Login,
    /// Payment card.
    Card,
    /// Private note.
    Note,
    /// Identity document.
    Identity,
    /// API credential.
    Api,
    /// Standalone verification code for an account kept elsewhere.
    VerificationCode,
}
impl From<&ItemKind> for GraphqlPasswordItemKind {
    fn from(kind: &ItemKind) -> Self {
        match kind {
            ItemKind::Login => Self::Login,
            ItemKind::Card => Self::Card,
            ItemKind::Note => Self::Note,
            ItemKind::Identity => Self::Identity,
            ItemKind::Api => Self::Api,
            ItemKind::VerificationCode => Self::VerificationCode,
        }
    }
}
impl From<GraphqlPasswordItemKind> for ItemKind {
    fn from(kind: GraphqlPasswordItemKind) -> Self {
        match kind {
            GraphqlPasswordItemKind::Login => Self::Login,
            GraphqlPasswordItemKind::Card => Self::Card,
            GraphqlPasswordItemKind::Note => Self::Note,
            GraphqlPasswordItemKind::Identity => Self::Identity,
            GraphqlPasswordItemKind::Api => Self::Api,
            GraphqlPasswordItemKind::VerificationCode => Self::VerificationCode,
        }
    }
}

/// What a grant allows.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "PasswordPermission")]
pub enum GraphqlPasswordPermission {
    /// Read metadata, reveal and copy.
    View,
    /// View, and change the item's fields and verification code.
    Edit,
}
impl From<Permission> for GraphqlPasswordPermission {
    fn from(permission: Permission) -> Self {
        match permission {
            Permission::View => Self::View,
            Permission::Edit => Self::Edit,
        }
    }
}
impl From<GraphqlPasswordPermission> for Permission {
    fn from(permission: GraphqlPasswordPermission) -> Self {
        match permission {
            GraphqlPasswordPermission::View => Self::View,
            GraphqlPasswordPermission::Edit => Self::Edit,
        }
    }
}

/// Who a human grant names. Agent grants are managed through agent review
/// and never appear as sharing.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "PasswordGranteeKind")]
pub enum GraphqlPasswordGranteeKind {
    /// One human member of the vault's team.
    User,
    /// Every current member of the vault's team.
    Team,
}

/// One person, or the whole team, an item is shared with.
#[derive(SimpleObject)]
#[graphql(name = "PasswordGrant")]
pub struct GraphqlPasswordGrant {
    /// Whether it names a person or the team.
    pub kind: GraphqlPasswordGranteeKind,
    /// The person's Macro user id, or the team's id.
    pub grantee_id: ID,
    /// What it allows.
    pub permission: GraphqlPasswordPermission,
}

/// How an agent sends an item's value.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "PasswordCredentialScheme")]
pub enum GraphqlPasswordCredentialScheme {
    /// `Authorization: Bearer <value>`.
    Bearer,
    /// The value as the whole of the header named by `header`.
    Header,
}

/// Where an agent may send an item's value, pinned by an agent.
#[derive(SimpleObject)]
#[graphql(name = "PasswordCredentialUse")]
pub struct GraphqlPasswordCredentialUse {
    /// Hostnames, exact or with one leading `*.`.
    pub hosts: Vec<String>,
    /// How the value is sent.
    pub scheme: GraphqlPasswordCredentialScheme,
    /// The header that carries it, for the `HEADER` scheme.
    pub header: Option<String>,
}
impl From<&CredentialUse> for GraphqlPasswordCredentialUse {
    fn from(credential_use: &CredentialUse) -> Self {
        let (scheme, header) = match credential_use.scheme() {
            CredentialScheme::Bearer => (GraphqlPasswordCredentialScheme::Bearer, None),
            CredentialScheme::Header(header) => (
                GraphqlPasswordCredentialScheme::Header,
                Some(header.as_str().to_owned()),
            ),
        };
        Self {
            hosts: credential_use
                .hosts()
                .iter()
                .map(|host| host.as_str().to_owned())
                .collect(),
            scheme,
            header,
        }
    }
}

/// Whether a manager may grant an agent their items, per agent, for one
/// request: the directory and rollout are read once per agent, not per item,
/// and different agents are looked up concurrently.
#[derive(Default)]
pub(crate) struct GrantTargets(std::sync::Mutex<HashMap<String, Arc<OnceCell<bool>>>>);
impl GrantTargets {
    async fn admits(
        &self,
        services: &PasswordsGraphqlContext,
        actor: &Actor,
        team: TeamId,
        agent: &MacroUserIdStr<'_>,
    ) -> async_graphql::Result<bool> {
        let cell = {
            let mut known = self.0.lock().map_err(|_| {
                crate::coded("grant targets unavailable", "INTERNAL_SERVER_ERROR", false)
            })?;
            known.entry(agent.as_ref().to_owned()).or_default().clone()
        };
        cell.get_or_try_init(|| async {
            match services.agents.grant_target(actor, team, agent).await {
                Ok(()) => Ok(true),
                Err(passwords::domain::agent::AgentError::NotFound) => Ok(false),
                Err(error) => Err(agent_error(error)),
            }
        })
        .await
        .copied()
    }
}

/// One item's metadata as the viewer sees it.
pub struct GraphqlPasswordItem {
    // Boxed: unions that carry an item stay small beside their deletion arm.
    item: Box<VaultItem>,
    actor: Actor,
    targets: Arc<GrantTargets>,
    /// Read as one row of a page: per-item review reads are refused there.
    listed: bool,
}
impl GraphqlPasswordItem {
    pub(crate) fn new(item: VaultItem, actor: Actor, targets: Arc<GrantTargets>) -> Self {
        Self {
            item: Box::new(item),
            actor,
            targets,
            listed: false,
        }
    }
    /// An item read as one row of a page.
    pub(crate) fn listed(item: VaultItem, actor: Actor, targets: Arc<GrantTargets>) -> Self {
        Self {
            listed: true,
            ..Self::new(item, actor, targets)
        }
    }
    fn item_team(&self) -> TeamId {
        self.item.view.metadata.team_id
    }
    fn item_id(&self) -> ItemId {
        self.item.view.metadata.id
    }
}

/// One item's metadata as the viewer sees it; never a value.
#[Object(name = "PasswordItem")]
impl GraphqlPasswordItem {
    /// The item's id.
    async fn id(&self) -> ID {
        ID(self.item_id().0.to_string())
    }
    /// The vault holding it; a team vault's id is its team's id.
    async fn vault_id(&self) -> ID {
        ID(self.item_team().0.to_string())
    }
    /// Display name.
    async fn name(&self) -> &str {
        &self.item.view.metadata.name
    }
    /// Template.
    async fn kind(&self) -> GraphqlPasswordItemKind {
        (&self.item.view.metadata.kind).into()
    }
    /// Website, without credentials.
    async fn url(&self) -> Option<String> {
        self.item.view.metadata.url.clone().map(String::from)
    }
    /// The folder it is filed in.
    async fn folder_id(&self) -> Option<ID> {
        self.item
            .view
            .metadata
            .folder_id
            .map(|folder| ID(folder.to_string()))
    }
    /// The viewer's own private star.
    async fn favorite(&self) -> bool {
        self.item.view.metadata.favorite
    }
    /// Committed value version.
    async fn version(&self) -> i32 {
        self.item.view.metadata.version
    }
    /// Whether a verification code is set up; never the code or its seed.
    async fn has_totp(&self) -> bool {
        self.item.view.metadata.has_totp
    }
    /// Whether anyone besides its creator has a human grant.
    async fn shared(&self) -> bool {
        self.item.view.metadata.shared
    }
    /// Distinct people and teams it is shared with; the team counts once.
    async fn share_count(&self) -> usize {
        self.item.view.metadata.share_count
    }
    /// Whether the whole team may use it.
    async fn shared_with_team(&self) -> bool {
        self.item.view.shared_with_team
    }
    /// Whether the viewer may share, move or delete it: its creator or a team admin.
    async fn can_manage(&self) -> bool {
        self.item.view.can_manage
    }
    /// Whether the viewer may change its fields and verification code.
    async fn can_edit(&self) -> bool {
        self.item.view.can_edit
    }
    /// Where agents may send its value, once an agent pinned it.
    async fn credential_use(&self) -> Option<GraphqlPasswordCredentialUse> {
        self.item.view.credential_use.as_ref().map(Into::into)
    }
    /// The person who created it; it stays with the team after they leave.
    async fn creator_id(&self) -> ID {
        ID(self.item.creator_id.to_string())
    }
    /// When it was created.
    async fn created_at(&self) -> DateTime<Utc> {
        self.item.view.metadata.created_at
    }
    /// When its metadata last changed.
    async fn updated_at(&self) -> DateTime<Utc> {
        self.item.view.metadata.updated_at
    }
    /// When someone last revealed or copied it.
    async fn last_used_at(&self) -> Option<DateTime<Utc>> {
        self.item.view.metadata.last_used_at
    }
    /// Whether the viewer may grant this agent access to it: they manage it and
    /// the agent is one the team admits now. Null when that cannot be told
    /// right now (the agent directory is unavailable); the item still reads.
    async fn can_grant_to_agent(
        &self,
        ctx: &Context<'_>,
        agent_id: ID,
    ) -> async_graphql::Result<Option<bool>> {
        if !self.item.view.can_manage {
            return Ok(Some(false));
        }
        let Ok(agent) = MacroUserIdStr::parse_from_str(agent_id.as_str()) else {
            return Ok(Some(false));
        };
        match self
            .targets
            .admits(
                ctx.data::<PasswordsGraphqlContext>()?,
                &self.actor,
                self.item_team(),
                &agent,
            )
            .await
        {
            Ok(admits) => Ok(Some(admits)),
            Err(error) => {
                tracing::warn!(error = ?error.message, item_id = %self.item_id().0, "passwords grant target unknown");
                Ok(None)
            }
        }
    }
    /// Its human grants, read with the item; null unless the viewer manages it.
    async fn grants(&self) -> Option<Vec<GraphqlPasswordGrant>> {
        if !self.item.view.can_manage {
            return None;
        }
        Some(
            self.item
                .grants
                .iter()
                .filter_map(|grant| {
                    let kind = match grant.kind {
                        GranteeKind::User => GraphqlPasswordGranteeKind::User,
                        GranteeKind::Team => GraphqlPasswordGranteeKind::Team,
                        GranteeKind::Agent => return None,
                    };
                    Some(GraphqlPasswordGrant {
                        kind,
                        grantee_id: ID(grant.id.clone()),
                        permission: grant.permission.into(),
                    })
                })
                .collect(),
        )
    }
    /// One page of each agent's request for, or access to, it, by agent; null
    /// unless the viewer manages it and agent review is on for them, and null
    /// on an item read as a row of `items` (one review read per item): read
    /// it on `item(id)`.
    async fn agent_access(
        &self,
        ctx: &Context<'_>,
        #[graphql(default = 100)] limit: u8,
        cursor: Option<String>,
    ) -> async_graphql::Result<Option<GraphqlPasswordAgentAccessStatePage>> {
        if self.listed || !self.item.view.can_manage {
            return Ok(None);
        }
        let page = ctx
            .data::<PasswordsGraphqlContext>()?
            .agents
            .pending_requests(
                &self.actor,
                self.item_team(),
                ReviewQuery::parse(
                    Some(self.item_id().0.to_string()),
                    None,
                    Some(limit.to_string()),
                    cursor,
                ),
            )
            .await;
        match page {
            Ok(page) => Ok(Some(GraphqlPasswordAgentAccessStatePage {
                states: page
                    .requests
                    .into_iter()
                    .map(|state| GraphqlPasswordAgentAccessState::new(self.item_team(), state))
                    .collect(),
                next_cursor: page.next_cursor,
            })),
            Err(passwords::domain::agent::AgentError::NotFound) => Ok(None),
            Err(error) => Err(agent_error(error)),
        }
    }
}

/// A folder in a vault.
pub struct GraphqlPasswordFolder(pub(crate) Folder);

/// A folder in a vault.
#[Object(name = "PasswordFolder")]
impl GraphqlPasswordFolder {
    /// The folder's id.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }
    /// The vault holding it; a team vault's id is its team's id.
    async fn vault_id(&self) -> ID {
        ID(self.0.team_id.0.to_string())
    }
    /// Display name.
    async fn name(&self) -> &str {
        &self.0.name
    }
    /// The folder it sits in; null at the top level.
    async fn parent_id(&self) -> Option<ID> {
        self.0.parent_id.map(|parent| ID(parent.to_string()))
    }
}

/// Where an agent's request stands.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "PasswordAgentRequestStatus")]
pub enum GraphqlPasswordAgentRequestStatus {
    /// Awaiting review.
    Pending,
    /// Granted with standing approval.
    Approved,
    /// Refused.
    Denied,
    /// Approved, then taken back.
    Revoked,
}

/// Whether an agent can use an item now.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "PasswordAgentAccessStatus")]
pub enum GraphqlPasswordAgentAccessStatus {
    /// It can use it.
    Usable,
    /// It must ask first.
    RequestAccess,
    /// It asked; nobody has decided.
    Pending,
}
impl From<AccessStatus> for GraphqlPasswordAgentAccessStatus {
    fn from(status: AccessStatus) -> Self {
        match status {
            AccessStatus::Usable => Self::Usable,
            AccessStatus::RequestAccess => Self::RequestAccess,
            AccessStatus::Pending => Self::Pending,
        }
    }
}

/// Why an agent can use an item.
#[derive(Enum, Copy, Clone, Debug, PartialEq, Eq)]
#[graphql(name = "PasswordAgentUseBasis")]
pub enum GraphqlPasswordAgentUseBasis {
    /// It created the item.
    CreatorGrant,
    /// A reviewer approved it.
    ApprovedGrant,
}

/// An agent's access to one item.
#[derive(SimpleObject)]
#[graphql(name = "PasswordAgentItemAccess")]
pub struct GraphqlPasswordAgentItemAccess {
    /// Whether it can use the item now.
    pub status: GraphqlPasswordAgentAccessStatus,
    /// Why, when usable.
    pub use_basis: Option<GraphqlPasswordAgentUseBasis>,
    /// Its current Agent grant, which a reviewer can remove.
    pub grant_permission: Option<GraphqlPasswordPermission>,
    /// Revision a revocation names.
    pub permission_revision: i64,
}
impl From<AgentItemAccess> for GraphqlPasswordAgentItemAccess {
    fn from(access: AgentItemAccess) -> Self {
        Self {
            status: access.status.into(),
            use_basis: access.use_basis.map(|basis| match basis {
                UseBasis::CreatorGrant => GraphqlPasswordAgentUseBasis::CreatorGrant,
                UseBasis::ApprovedGrant => GraphqlPasswordAgentUseBasis::ApprovedGrant,
            }),
            grant_permission: access.grant_permission.map(Into::into),
            permission_revision: access.permission_revision,
        }
    }
}

/// An agent's request for access to an item.
#[derive(SimpleObject)]
#[graphql(name = "PasswordAgentAccessRequest")]
pub struct GraphqlPasswordAgentAccessRequest {
    /// The request's id.
    pub id: ID,
    /// The vault; a team vault's id is its team's id.
    pub vault_id: ID,
    /// The item asked for.
    pub item_id: ID,
    /// The agent's account id.
    pub agent_account_id: ID,
    /// What it asked for.
    pub permission: GraphqlPasswordPermission,
    /// Where it stands.
    pub status: GraphqlPasswordAgentRequestStatus,
    /// Revision a resolution names.
    pub revision: i64,
    /// When it last changed.
    pub updated_at: DateTime<Utc>,
}
impl GraphqlPasswordAgentAccessRequest {
    /// The request a state carries, when it carries one.
    pub(crate) fn from_state(team: TeamId, state: &AgentAccessRequestState) -> Option<Self> {
        let status = match state.status {
            RequestStatus::None => return None,
            RequestStatus::Pending => GraphqlPasswordAgentRequestStatus::Pending,
            RequestStatus::Approved => GraphqlPasswordAgentRequestStatus::Approved,
            RequestStatus::Denied => GraphqlPasswordAgentRequestStatus::Denied,
            RequestStatus::Revoked => GraphqlPasswordAgentRequestStatus::Revoked,
        };
        Some(Self {
            id: ID(state.request_id?.to_string()),
            vault_id: ID(team.0.to_string()),
            item_id: ID(state.item_id.0.to_string()),
            agent_account_id: ID(state.agent_account_id.to_string()),
            permission: state.permission?.into(),
            status,
            revision: state.revision,
            updated_at: state.updated_at?,
        })
    }
}

/// One agent's state on one item: embedded in the item, keyed by nothing.
#[derive(SimpleObject)]
#[graphql(name = "PasswordAgentAccessState")]
pub struct GraphqlPasswordAgentAccessState {
    /// The item.
    pub item_id: ID,
    /// The agent's account id.
    pub agent_account_id: ID,
    /// Its current or last request, when it made one.
    pub request: Option<GraphqlPasswordAgentAccessRequest>,
    /// Whether it can use the item now.
    pub access: GraphqlPasswordAgentItemAccess,
}
impl GraphqlPasswordAgentAccessState {
    pub(crate) fn new(team: TeamId, state: AgentAccessRequestState) -> Self {
        Self {
            item_id: ID(state.item_id.0.to_string()),
            agent_account_id: ID(state.agent_account_id.to_string()),
            request: GraphqlPasswordAgentAccessRequest::from_state(team, &state),
            access: state.access.into(),
        }
    }
}

/// A page of a vault's items.
#[derive(SimpleObject)]
#[graphql(name = "PasswordItemPage")]
pub struct GraphqlPasswordItemPage {
    /// Items in the query's order.
    pub items: Vec<GraphqlPasswordItem>,
    /// Pass as `cursor` for the next page; null on the last page.
    pub next_cursor: Option<String>,
}

/// A page of agents' states on items.
#[derive(SimpleObject)]
#[graphql(name = "PasswordAgentAccessStatePage")]
pub struct GraphqlPasswordAgentAccessStatePage {
    /// States in the review's order.
    pub states: Vec<GraphqlPasswordAgentAccessState>,
    /// Pass as `cursor` for the next page; null on the last page.
    pub next_cursor: Option<String>,
}

/// A page of pending agent requests.
#[derive(SimpleObject)]
#[graphql(name = "PasswordAgentAccessRequestPage")]
pub struct GraphqlPasswordAgentAccessRequestPage {
    /// Requests in id order.
    pub requests: Vec<GraphqlPasswordAgentAccessRequest>,
    /// Pass as `cursor` for the next page; null on the last page.
    pub next_cursor: Option<String>,
}

/// A vault as the viewer sees it.
pub struct GraphqlPasswordVault {
    pub(crate) team: TeamId,
    pub(crate) actor: Actor,
    pub(crate) targets: Arc<GrantTargets>,
}

/// A vault as the viewer sees it. Today every vault is a team's, and its id
/// is the team's id.
#[Object(name = "PasswordVault")]
impl GraphqlPasswordVault {
    /// The vault's id.
    async fn id(&self) -> ID {
        ID(self.team.0.to_string())
    }
    /// A page of the items the viewer can see, metadata only. Without a
    /// search, by name; with one, those containing it first, then those it
    /// resembles, then newest.
    async fn items(
        &self,
        ctx: &Context<'_>,
        filter: Option<PasswordItemFilter>,
        #[graphql(default = 500)] limit: u16,
        cursor: Option<String>,
    ) -> async_graphql::Result<GraphqlPasswordItemPage> {
        let services = ctx.data::<PasswordsGraphqlContext>()?;
        let filter = filter.unwrap_or_default();
        let cursor = cursor
            .map(|cursor| passwords::domain::models::ItemCursor::decode(&cursor))
            .transpose()
            .map_err(vault_error)?;
        let query = ItemQuery {
            search: filter.search.unwrap_or_default(),
            kinds: filter
                .kinds
                .unwrap_or_default()
                .into_iter()
                .map(Into::into)
                .collect(),
            folder: filter
                .folder_id
                .map(|folder| Uuid::parse_str(folder.as_str()))
                .transpose()
                .map_err(|_| crate::bad_input("folderId is not a folder id"))?,
            favorites_only: filter.favorites_only.unwrap_or(false),
            managed_only: false,
            limit,
            cursor,
        };
        let page = match filter.grantable_to_agent {
            None => services
                .vault
                .list_page(&self.actor, self.team, query)
                .await
                .map_err(vault_error)?,
            Some(agent) => {
                let agent = MacroUserIdStr::parse_from_str(agent.as_str())
                    .map_err(|_| crate::bad_input("grantableToAgent is not an account id"))?;
                match services
                    .agents
                    .grantable_items(&self.actor, self.team, &agent, query)
                    .await
                {
                    Ok(page) => page,
                    // An agent the viewer cannot grant anything: no items.
                    Err(passwords::domain::agent::AgentError::NotFound) => {
                        return Ok(GraphqlPasswordItemPage {
                            items: vec![],
                            next_cursor: None,
                        });
                    }
                    Err(error) => return Err(agent_error(error)),
                }
            }
        };
        Ok(GraphqlPasswordItemPage {
            items: page
                .items
                .into_iter()
                .map(|item| {
                    GraphqlPasswordItem::listed(item, self.actor.clone(), self.targets.clone())
                })
                .collect(),
            next_cursor: page.next_cursor.map(|cursor| cursor.encode()),
        })
    }
    /// One item; null when it is gone or hidden from the viewer.
    async fn item(
        &self,
        ctx: &Context<'_>,
        id: ID,
    ) -> async_graphql::Result<Option<GraphqlPasswordItem>> {
        let Ok(item) = Uuid::parse_str(id.as_str()) else {
            return Ok(None);
        };
        crate::query::visible_item(
            ctx.data::<PasswordsGraphqlContext>()?,
            &self.actor,
            self.team,
            ItemId(item),
            self.targets.clone(),
        )
        .await
    }
    /// Every folder, by name.
    async fn folders(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Vec<GraphqlPasswordFolder>> {
        Ok(ctx
            .data::<PasswordsGraphqlContext>()?
            .vault
            .folders(&self.actor, self.team)
            .await
            .map_err(vault_error)?
            .into_iter()
            .map(GraphqlPasswordFolder)
            .collect())
    }
    /// Pending agent requests on the items the viewer manages; empty when
    /// agent review is off for them.
    async fn agent_access_requests(
        &self,
        ctx: &Context<'_>,
        #[graphql(default = 100)] limit: u8,
        cursor: Option<String>,
    ) -> async_graphql::Result<GraphqlPasswordAgentAccessRequestPage> {
        let page = ctx
            .data::<PasswordsGraphqlContext>()?
            .agents
            .pending_requests(
                &self.actor,
                self.team,
                ReviewQuery::parse(None, None, Some(limit.to_string()), cursor),
            )
            .await;
        match page {
            Ok(page) => Ok(GraphqlPasswordAgentAccessRequestPage {
                requests: page
                    .requests
                    .iter()
                    .filter_map(|state| {
                        GraphqlPasswordAgentAccessRequest::from_state(self.team, state)
                    })
                    .collect(),
                next_cursor: page.next_cursor,
            }),
            Err(passwords::domain::agent::AgentError::NotFound) => {
                Ok(GraphqlPasswordAgentAccessRequestPage {
                    requests: vec![],
                    next_cursor: None,
                })
            }
            Err(error) => Err(agent_error(error)),
        }
    }
    /// One page of one agent's requests and access across the items the viewer
    /// manages, by item; empty when agent review is off for them.
    async fn agent_access(
        &self,
        ctx: &Context<'_>,
        agent_account_id: ID,
        #[graphql(default = 100)] limit: u8,
        cursor: Option<String>,
    ) -> async_graphql::Result<GraphqlPasswordAgentAccessStatePage> {
        let page = ctx
            .data::<PasswordsGraphqlContext>()?
            .agents
            .pending_requests(
                &self.actor,
                self.team,
                ReviewQuery::parse(
                    None,
                    Some(agent_account_id.to_string()),
                    Some(limit.to_string()),
                    cursor,
                ),
            )
            .await;
        match page {
            Ok(page) => Ok(GraphqlPasswordAgentAccessStatePage {
                states: page
                    .requests
                    .into_iter()
                    .map(|state| GraphqlPasswordAgentAccessState::new(self.team, state))
                    .collect(),
                next_cursor: page.next_cursor,
            }),
            Err(passwords::domain::agent::AgentError::NotFound) => {
                Ok(GraphqlPasswordAgentAccessStatePage {
                    states: vec![],
                    next_cursor: None,
                })
            }
            Err(error) => Err(agent_error(error)),
        }
    }
}
