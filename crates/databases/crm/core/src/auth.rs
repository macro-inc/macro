//! Capability tokens for authorized CRM service calls.
//!
//! Each per-entity / per-team CRM service method takes one of these
//! receipt wrappers instead of raw ids. A receipt bundles a verified
//! [`EntityAccessReceipt`] — the capability, mintable only by the
//! `entity_access` trusted seam — with the owning `team_id` the CRM
//! repository scopes its queries by. Holding a receipt is a
//! compile-time proof that the caller passed the access check for the
//! entity it addresses; there is no way to call a per-entity CRM method
//! with a bare UUID.
//!
//! Company and contact receipts are minted by core-owned factories over the
//! entity access port. Authenticated factories check current permission before
//! minting; internal factories consume an existing typed capability and retain
//! it unchanged while resolving its team binding. Raw constructors remain
//! private. Team receipts derive their team id from an existing team capability.
//! Unchecked convenience constructors remain crate-private and test-only.

use entity_access_core::models::{
    AccessError, Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType,
    ImportAccess, RequiredPermission, TeamRole,
};
use entity_access_core::ports::EntityAccessService;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::model::{CrmError, CrmPermissionRole};

/// Current CRM access, read without a permission cache from the primary database.
/// Contribution consent is deliberately outside this contract.
pub trait CrmMemberAccess: Send + Sync {
    /// Whether this current team member may use CRM records.
    fn member_has_crm_access(
        &self,
        team_id: Uuid,
        user_id: &str,
    ) -> impl Future<Output = Result<bool, CrmError>> + Send;
}

/// Classify an import caller from one read of their membership (`current`:
/// their team and whether they may use its CRM): out of the request's team
/// (in another, or in none) is a team change; in it without CRM access is a
/// refusal.
pub fn import_membership(
    current: Option<(Uuid, bool)>,
    request_team: Uuid,
) -> Result<(), CrmError> {
    match current {
        Some((team_id, true)) if team_id == request_team => Ok(()),
        Some((team_id, false)) if team_id == request_team => Err(CrmError::AccessDenied),
        _ => Err(CrmError::ImportTeamChanged),
    }
}

/// Classify an import check by the membership it read with its entity: a
/// membership refusal first (whatever the entity, since a direct or channel
/// grant outlives the team), else the entity's own decision.
pub(crate) fn import_access<Access>(
    found: ImportAccess<Access>,
    request_team: Uuid,
) -> Result<Access, CrmError> {
    import_membership(
        found
            .membership
            .map(|member| (member.team_id, member.crm_allowed)),
        request_team,
    )?;
    Ok(found.access)
}

#[cfg(test)]
mod test;

/// The stage at which an authenticated CRM capability could not be created.
/// Adapters retain the distinction between a failed lookup and a failed mint.
#[derive(Debug, thiserror::Error)]
pub enum CrmReceiptError {
    /// The current entity/team permission lookup failed.
    #[error(transparent)]
    Lookup(AccessError),
    /// The current permission does not satisfy the requested capability.
    #[error("User does not have access to the requested resource")]
    Insufficient,
    /// The entity access layer refused the authenticated capability.
    #[error(transparent)]
    Mint(AccessError),
}

impl CrmReceiptError {
    /// Recover the original access error for transport response mapping.
    pub fn into_access_error(self) -> AccessError {
        match self {
            Self::Lookup(error) | Self::Mint(error) => error,
            Self::Insufficient => AccessError::Unauthorized,
        }
    }
}

/// Capability token for a CRM service call addressing a single company.
///
/// `receipt`'s entity is the `CrmCompany`; `team_id` is the owning team
/// and `team_role` the caller's role on it, both resolved at mint time.
#[derive(Debug)]
pub struct CrmCompanyReceipt<T: RequiredPermission> {
    receipt: EntityAccessReceipt<T>,
    team_id: Uuid,
    team_role: TeamRole,
}

impl<T: RequiredPermission> CrmCompanyReceipt<T> {
    /// Resolve aliases and current access for an acting user, and mint a
    /// bound capability for the company the id names now.
    /// Lookup, permission validation, and authenticated minting run in that order.
    pub async fn for_user(
        service: &impl EntityAccessService,
        actor: MacroUserIdStr<'static>,
        entity_id: String,
    ) -> Result<Self, CrmReceiptError> {
        let entity_id = service
            .current_entity_id(&entity_id, EntityType::CrmCompany)
            .await
            .map_err(CrmReceiptError::Lookup)?;
        Self::for_current_id(service, actor, entity_id).await
    }

    /// [`Self::for_user`] for an id the caller already resolved with
    /// `current_entity_id`, so the alias lookup runs once.
    pub async fn for_current_id(
        service: &impl EntityAccessService,
        actor: MacroUserIdStr<'static>,
        entity_id: String,
    ) -> Result<Self, CrmReceiptError> {
        let (permission, team_id, team_role) = service
            .get_crm_entity_permission_with_team(Some(&actor), &entity_id, EntityType::CrmCompany)
            .await
            .map_err(CrmReceiptError::Lookup)?;
        if !permission.satisfies::<T>() {
            return Err(CrmReceiptError::Insufficient);
        }
        let receipt = EntityAccessReceipt::try_new_authenticated_user(
            actor,
            Entity {
                entity_id,
                entity_type: EntityType::CrmCompany,
            },
            permission,
        )
        .map_err(CrmReceiptError::Mint)?;
        Ok(Self::new(receipt, team_id, team_role))
    }

    /// Bind an existing internal company capability to its current owning team.
    /// The supplied capability is retained unchanged, including its permission and auth context.
    /// Team and role facts are obtained only from the entity access port.
    pub async fn from_internal_receipt(
        service: &impl EntityAccessService,
        receipt: EntityAccessReceipt<T>,
    ) -> Result<Self, AccessError> {
        if receipt.entity().entity_type != EntityType::CrmCompany
            || !matches!(receipt.auth(), EntityAccessAuth::Internal)
        {
            return Err(AccessError::Unauthorized);
        }
        let (_, team_id, team_role) = service
            .get_crm_entity_permission_with_team(
                None,
                &receipt.entity().entity_id,
                EntityType::CrmCompany,
            )
            .await?;
        Ok(Self::new(receipt, team_id, team_role))
    }

    /// Wrap a capability and binding facts resolved by the core factories.
    pub(crate) fn new(receipt: EntityAccessReceipt<T>, team_id: Uuid, team_role: TeamRole) -> Self {
        Self {
            receipt,
            team_id,
            team_role,
        }
    }

    /// The owning team the repository scopes its query by.
    pub fn team_id(&self) -> Uuid {
        self.team_id
    }

    /// The underlying verified access receipt.
    pub fn receipt(&self) -> &EntityAccessReceipt<T> {
        &self.receipt
    }

    /// The acting member, if the capability is scoped to one.
    pub(crate) fn member_user(&self) -> Option<&str> {
        receipt_member_user(self.receipt.auth())
    }

    /// The addressed company id. Errors if the receipt is not for a
    /// `CrmCompany` (defensive — the type is only minted for company
    /// receipts) or the id is malformed.
    pub(crate) fn company_id(&self) -> Result<Uuid, CrmError> {
        if self.receipt.entity().entity_type != EntityType::CrmCompany {
            return Err(CrmError::InvalidRequest(
                "receipt is not for a CrmCompany".into(),
            ));
        }
        Uuid::parse_str(&self.receipt.entity().entity_id)
            .map_err(|_| CrmError::InvalidRequest("invalid company id".into()))
    }

    /// Whether the caller's team role reveals hidden rows (admin/owner).
    pub(crate) fn include_hidden(&self) -> bool {
        self.has_admin_role()
    }

    /// Whether the caller's actual team role is admin/owner. Used by the
    /// service to gate governance mutations (hide, email sync) that every
    /// role can otherwise reach now that members hold Edit.
    pub(crate) fn has_admin_role(&self) -> bool {
        self.team_role >= TeamRole::Admin
    }

    /// Test-only: mints an `Owner` receipt with no access check.
    #[cfg(test)]
    pub(crate) fn dangerously_internal(company_id: Uuid, team_id: Uuid) -> Self {
        Self::dangerously_internal_with_role(company_id, team_id, TeamRole::Owner)
    }

    /// Test-only: like [`Self::dangerously_internal`] with an explicit role.
    #[cfg(test)]
    pub(crate) fn dangerously_internal_with_role(
        company_id: Uuid,
        team_id: Uuid,
        team_role: TeamRole,
    ) -> Self {
        Self {
            receipt: EntityAccessReceipt::dangerously_assert_internal_user(
                &company_id.to_string(),
                EntityType::CrmCompany,
            ),
            team_id,
            team_role,
        }
    }
}

/// Capability token for a CRM service call addressing a single contact.
///
/// `receipt`'s entity is the `CrmContact`; `team_id` is the team that
/// owns the contact's parent company and `team_role` the caller's role
/// on it, both resolved at mint time.
#[derive(Debug)]
pub struct CrmContactReceipt<T: RequiredPermission> {
    receipt: EntityAccessReceipt<T>,
    team_id: Uuid,
    team_role: TeamRole,
}

impl<T: RequiredPermission> CrmContactReceipt<T> {
    /// Resolve current access for an acting user and mint a bound contact capability.
    /// Lookup, permission validation, and authenticated minting run in that order.
    pub async fn for_user(
        service: &impl EntityAccessService,
        actor: MacroUserIdStr<'static>,
        entity_id: String,
    ) -> Result<Self, CrmReceiptError> {
        let (permission, team_id, team_role) = service
            .get_crm_entity_permission_with_team(Some(&actor), &entity_id, EntityType::CrmContact)
            .await
            .map_err(CrmReceiptError::Lookup)?;
        if !permission.satisfies::<T>() {
            return Err(CrmReceiptError::Insufficient);
        }
        let receipt = EntityAccessReceipt::try_new_authenticated_user(
            actor,
            Entity {
                entity_id,
                entity_type: EntityType::CrmContact,
            },
            permission,
        )
        .map_err(CrmReceiptError::Mint)?;
        Ok(Self::new(receipt, team_id, team_role))
    }

    /// Bind an existing internal contact capability to its current owning team.
    /// The supplied capability is retained unchanged, including its permission and auth context.
    /// Team and role facts are obtained only from the entity access port.
    pub async fn from_internal_receipt(
        service: &impl EntityAccessService,
        receipt: EntityAccessReceipt<T>,
    ) -> Result<Self, AccessError> {
        if receipt.entity().entity_type != EntityType::CrmContact
            || !matches!(receipt.auth(), EntityAccessAuth::Internal)
        {
            return Err(AccessError::Unauthorized);
        }
        let (_, team_id, team_role) = service
            .get_crm_entity_permission_with_team(
                None,
                &receipt.entity().entity_id,
                EntityType::CrmContact,
            )
            .await?;
        Ok(Self::new(receipt, team_id, team_role))
    }

    /// Wrap a capability and binding facts resolved by the core factories.
    pub(crate) fn new(receipt: EntityAccessReceipt<T>, team_id: Uuid, team_role: TeamRole) -> Self {
        Self {
            receipt,
            team_id,
            team_role,
        }
    }

    /// The owning team the repository scopes its query by.
    pub fn team_id(&self) -> Uuid {
        self.team_id
    }

    /// The underlying verified access receipt.
    pub fn receipt(&self) -> &EntityAccessReceipt<T> {
        &self.receipt
    }

    /// The acting member, if the capability is scoped to one.
    pub(crate) fn member_user(&self) -> Option<&str> {
        receipt_member_user(self.receipt.auth())
    }

    /// The addressed contact id. Errors if the receipt is not for a
    /// `CrmContact` (defensive) or the id is malformed.
    pub(crate) fn contact_id(&self) -> Result<Uuid, CrmError> {
        if self.receipt.entity().entity_type != EntityType::CrmContact {
            return Err(CrmError::InvalidRequest(
                "receipt is not for a CrmContact".into(),
            ));
        }
        Uuid::parse_str(&self.receipt.entity().entity_id)
            .map_err(|_| CrmError::InvalidRequest("invalid contact id".into()))
    }

    /// Whether the caller's team role reveals hidden rows (admin/owner).
    pub(crate) fn include_hidden(&self) -> bool {
        self.has_admin_role()
    }

    /// Whether the caller's actual team role is admin/owner. Used by the
    /// service to gate governance mutations (hide) that every role can
    /// otherwise reach now that members hold Edit.
    pub(crate) fn has_admin_role(&self) -> bool {
        self.team_role >= TeamRole::Admin
    }

    /// Test-only: mints an `Owner` receipt with no access check.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn dangerously_internal(contact_id: Uuid, team_id: Uuid) -> Self {
        Self::dangerously_internal_with_role(contact_id, team_id, TeamRole::Owner)
    }

    /// Test-only: like [`Self::dangerously_internal`] with an explicit role.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn dangerously_internal_with_role(
        contact_id: Uuid,
        team_id: Uuid,
        team_role: TeamRole,
    ) -> Self {
        Self {
            receipt: EntityAccessReceipt::dangerously_assert_internal_user(
                &contact_id.to_string(),
                EntityType::CrmContact,
            ),
            team_id,
            team_role,
        }
    }
}

/// Capability token for a team-level CRM service call (e.g. listing the
/// team's companies for the soup feed) that isn't keyed on a single
/// entity.
///
/// `receipt`'s entity is the `Team`; `team_id` equals its entity id.
#[derive(Debug)]
pub struct CrmTeamReceipt<T: RequiredPermission> {
    receipt: EntityAccessReceipt<T>,
    team_id: Uuid,
}

impl<T: RequiredPermission> CrmTeamReceipt<T> {
    /// Mint a CRM team receipt using the authenticated user's current team membership.
    pub async fn for_user(
        service: &impl EntityAccessService,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<Self, AccessError> {
        let team = service
            .get_user_team(&user_id)
            .await?
            .ok_or(AccessError::UnauthorizedWithMessage("not in a team"))?;
        let receipt = EntityAccessReceipt::try_new_authenticated_user(
            user_id,
            Entity {
                entity_id: team.team_id.to_string(),
                entity_type: EntityType::Team,
            },
            EntityPermission::TeamRole { role: team.role },
        )?;
        Ok(Self {
            receipt,
            team_id: team.team_id,
        })
    }

    /// Mint from a verified team-scoped access receipt (e.g. one
    /// produced by `MacroUserTeamExtractorV2`). Public because the receipt
    /// is itself the capability and `team_id` is derived from its entity
    /// id, so nothing can be forged. Errors if the receipt is not for a
    /// `Team` or the id is malformed.
    pub fn from_team_receipt(receipt: EntityAccessReceipt<T>) -> Result<Self, CrmError> {
        if receipt.entity().entity_type != EntityType::Team {
            return Err(CrmError::InvalidRequest("receipt is not for a Team".into()));
        }
        let team_id =
            Uuid::parse_str(&receipt.entity().entity_id).map_err(|_| CrmError::InvalidTeamId)?;
        Ok(Self { receipt, team_id })
    }

    /// Revalidate member access before a team-scoped CRM operation. Team bots
    /// retain their verified team scope; user-scoped bots follow their actor.
    pub async fn check_access(&self, repository: &impl CrmMemberAccess) -> Result<(), CrmError> {
        use entity_access_core::models::{BotReceiptScope, EntityAccessAuth};
        let user = match self.receipt.auth() {
            EntityAccessAuth::Authenticated(user) => user,
            EntityAccessAuth::Bot(bot) => match bot.scope() {
                BotReceiptScope::User { acting_user } => acting_user,
                BotReceiptScope::Team { team_id } if *team_id == self.team_id => return Ok(()),
                _ => return Err(CrmError::AccessDenied),
            },
            EntityAccessAuth::Internal => return Ok(()),
            EntityAccessAuth::Unauthenticated => return Err(CrmError::AccessDenied),
        };
        if repository
            .member_has_crm_access(self.team_id, user.as_ref())
            .await?
        {
            Ok(())
        } else {
            Err(CrmError::AccessDenied)
        }
    }

    /// The team whose records the call addresses.
    pub fn team_id(&self) -> Uuid {
        self.team_id
    }

    /// The member the receipt acts for: its user, or the user a user-scoped
    /// bot acts for; `None` for a team-scoped bot or an internal call.
    pub(crate) fn member_user(&self) -> Option<&str> {
        receipt_member_user(self.receipt.auth())
    }

    /// The underlying verified access receipt.
    pub fn receipt(&self) -> &EntityAccessReceipt<T> {
        &self.receipt
    }

    /// Whether the caller's team role reveals hidden rows (admin/owner).
    /// Derived from the receipt's actual team role, so the service — not
    /// the caller — enforces the hidden gate.
    pub(crate) fn include_hidden(&self) -> bool {
        self.has_admin_role()
    }

    /// Whether the caller's actual team role is admin/owner. Used by the
    /// service to gate admin-only mutations that share an endpoint with
    /// member-level ones (e.g. the governance fields of team settings).
    pub(crate) fn has_admin_role(&self) -> bool {
        self.satisfies_permission_role(CrmPermissionRole::Admin)
    }

    /// Whether the caller's team role meets a configurable CRM threshold.
    pub(crate) fn satisfies_permission_role(&self, role: CrmPermissionRole) -> bool {
        let required = match role {
            CrmPermissionRole::Admin => TeamRole::Admin,
            CrmPermissionRole::Owner => TeamRole::Owner,
        };
        self.receipt.entity_permission().allows_team_role(required)
    }

    /// Test-only: mints an `Owner` receipt with no access check.
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn dangerously_internal(team_id: Uuid) -> Self {
        Self {
            receipt: EntityAccessReceipt::dangerously_assert_internal_user(
                &team_id.to_string(),
                EntityType::Team,
            ),
            team_id,
        }
    }
}

fn receipt_member_user(auth: &EntityAccessAuth) -> Option<&str> {
    use entity_access_core::models::{BotReceiptScope, EntityAccessAuth};
    match auth {
        EntityAccessAuth::Authenticated(user) => Some(user.as_ref()),
        EntityAccessAuth::Bot(bot) => match bot.scope() {
            BotReceiptScope::User { acting_user } => Some(acting_user.as_ref()),
            _ => None,
        },
        EntityAccessAuth::Internal | EntityAccessAuth::Unauthenticated => None,
    }
}
