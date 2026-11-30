//! Contains the models for teams

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use macro_user_id::{
    cowlike::CowLike, email::Email, lowercased::Lowercase, user_id::MacroUserIdStr,
};
use model_user::Language;
use models_permissions::share_permission::LinkShare;
use roles_and_permissions::domain::model::{ProductTier, RoleId, UserRolesAndPermissionsError};

use crate::domain::owned_entity_cleanup::OwnedEntityCleanupError;

mod domain_join;
mod error;
mod invite_link;

pub use domain_join::{DomainTeam, JoinTeamByDomainError};
pub use error::*;
pub use invite_link::{
    JoinTeamByInviteLinkError, ManageTeamInviteLinkError, TeamInviteLinkTeam, TeamInviteLinkToken,
};

/// Team plans
#[derive(
    Eq,
    PartialEq,
    Debug,
    Clone,
    PartialOrd,
    Copy,
    std::cmp::Ord,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "\"team_plan\"", rename_all = "snake_case")
)]
#[serde(rename_all = "snake_case")]
pub enum TeamPlan {
    /// Idea team plan
    Idea,
    /// Pre-seed team plan
    PreSeed,
    /// Seed team plan
    Seed,
    /// Series A team plan
    SeriesA,
    /// Growth team plan
    Growth,
}

/// Slug assigned when a team name cannot be converted to a valid team slug.
pub const DEFAULT_TEAM_SLUG: &str = "MACRO";

const MAX_TEAM_SLUG_LEN: usize = 20;

pub(crate) fn normalize_team_slug(slug: &str) -> Result<String, TeamError> {
    let mut normalized = String::new();
    let mut last_was_separator = false;

    for ch in slug.chars() {
        let normalized_char = if ch.is_ascii_alphabetic() {
            ch.to_ascii_uppercase()
        } else if ch == '_' || ch == '-' || ch.is_ascii_whitespace() {
            '_'
        } else {
            return Err(TeamError::BadRequest(
                "team slug may only contain ASCII letters, spaces, hyphens, and underscores"
                    .to_string(),
            ));
        };

        if normalized_char == '_' {
            if !normalized.is_empty() && !last_was_separator {
                normalized.push('_');
            }
            last_was_separator = true;
        } else {
            normalized.push(normalized_char);
            last_was_separator = false;
        }
    }

    while normalized.ends_with('_') {
        normalized.pop();
    }

    if normalized.is_empty() {
        return Err(TeamError::BadRequest(
            "team slug cannot be empty".to_string(),
        ));
    }

    if normalized.len() > MAX_TEAM_SLUG_LEN {
        return Err(TeamError::BadRequest(format!(
            "team slug cannot be longer than {MAX_TEAM_SLUG_LEN} characters"
        )));
    }

    Ok(normalized)
}

pub(crate) fn team_slug_from_name(team_name: &str) -> String {
    normalize_team_slug(team_name).unwrap_or_else(|_| DEFAULT_TEAM_SLUG.to_string())
}

#[derive(
    Eq,
    PartialEq,
    Debug,
    Clone,
    PartialOrd,
    Copy,
    std::cmp::Ord,
    serde::Serialize,
    serde::Deserialize,
)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "\"team_role\"", rename_all = "lowercase")
)]
#[serde(rename_all = "lowercase")]
/// Ordered from least to most access top -> bottom
pub enum TeamRole {
    /// The user is a member of the team
    Member,
    /// The user is an admin of the team
    Admin,
    /// The user is the owner of the team
    Owner,
}

impl std::fmt::Display for TeamRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TeamRole::Member => write!(f, "member"),
            TeamRole::Admin => write!(f, "admin"),
            TeamRole::Owner => write!(f, "owner"),
        }
    }
}

/// The paid plan a seat is billed at. Every member of a paying team has one;
/// a team may mix them, and its Stripe subscription carries one seat item per
/// plan in use. Variants are ordered cheapest first, so `<` compares plans.
#[derive(
    Eq, PartialEq, PartialOrd, Ord, Debug, Clone, Copy, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "\"seat_plan\"", rename_all = "snake_case")
)]
#[serde(rename_all = "snake_case")]
pub enum SeatPlan {
    /// The $40/seat/month plan (shown as Pro), billed monthly only.
    Premium,
    /// The $80/seat/month plan billed annually, or $90 month to month, with a
    /// larger AI allowance and higher routine limits.
    Business,
    /// The $200/seat/month plan billed annually, or $220 month to month, with
    /// the largest AI allowance.
    Max,
}

impl SeatPlan {
    /// Every plan, cheapest first.
    pub const ALL: [SeatPlan; 3] = [SeatPlan::Premium, SeatPlan::Business, SeatPlan::Max];

    /// Plans available for a new purchase or plan move.
    pub const PURCHASABLE: [SeatPlan; 3] = Self::ALL;

    /// The cheapest plan sold for a subscription billed every `cadence`.
    /// Premium is sold monthly only, so annual subscriptions start at
    /// Business.
    pub fn cheapest_at(cadence: BillingCadence) -> Self {
        match cadence {
            BillingCadence::Year => SeatPlan::Business,
            BillingCadence::Day | BillingCadence::Week | BillingCadence::Month => SeatPlan::Premium,
        }
    }

    /// The role tier recorded on a user holding this seat.
    pub fn product_tier(self) -> ProductTier {
        match self {
            SeatPlan::Premium => ProductTier::Opus,
            SeatPlan::Business => ProductTier::Business,
            SeatPlan::Max => ProductTier::Max,
        }
    }

    /// The subscription role that records this seat's tier on a user.
    pub fn role(self) -> RoleId {
        self.product_tier().role()
    }

    /// The tier roles of every other plan, to drop when a seat moves here.
    pub fn other_tier_roles(self) -> Vec<RoleId> {
        let keep = self.role();
        ProductTier::ALL
            .iter()
            .map(ProductTier::role)
            .filter(|role| *role != keep)
            .collect()
    }

    /// The plan a user's roles say they are on. `sub_max` wins over
    /// `sub_business`; any other (or no) paid role is Premium, the plan every
    /// seat starts on.
    pub fn from_roles(roles: &HashSet<RoleId>) -> Self {
        if roles.contains(&RoleId::SubMax) {
            SeatPlan::Max
        } else if roles.contains(&RoleId::SubBusiness) {
            SeatPlan::Business
        } else {
            SeatPlan::Premium
        }
    }
}

/// One user's seat on a team that bills seats (enterprise, or paying with an
/// active subscription).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserTeamSeat {
    /// The seat plan assigned to this user on the team.
    pub plan: SeatPlan,
    /// Whether the team is an enterprise team (billed out of band).
    pub enterprise: bool,
}

impl std::fmt::Display for SeatPlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SeatPlan::Premium => write!(f, "premium"),
            SeatPlan::Business => write!(f, "business"),
            SeatPlan::Max => write!(f, "max"),
        }
    }
}

/// Historical production price ids that resolve to Premium, as the
/// webhook's unknown-price fallback gave them before the Stripe inbox. They
/// are no longer sold; subscribers still on them keep Premium entitlements.
pub const LEGACY_PREMIUM_PRICE_IDS: [&str; 10] = [
    "price_1PnRu9JaD7zvQeOBbExpFxPX",
    "price_1KnR08JaD7zvQeOB7S30pQ0C",
    "price_1R4534JaD7zvQeOBnyHpk46u",
    "price_1QkYJ7JaD7zvQeOBULL5LfzK",
    "price_1Qct0VJaD7zvQeOBrm90jWcu",
    "price_1Q3Nz7JaD7zvQeOBuAWaJW0o",
    "price_1PWjFJJaD7zvQeOBPPfc00Lo",
    "price_1PMGAEJaD7zvQeOBCU4pxeVv",
    "price_1PLvmeJaD7zvQeOBqWj1lWp8",
    "price_1PbnpmJaD7zvQeOBU8VQg0Wa",
];

/// A seat moving to a cheaper plan at renewal.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct SeatDowngrade {
    /// The plan the seat is billed at until renewal.
    pub from: SeatPlan,
    /// The cheaper plan it renews on.
    pub to: SeatPlan,
}

/// One plan's Stripe seat prices.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanPrices {
    /// The price sold for monthly billing, if the plan is sold monthly.
    pub monthly: Option<stripe::PriceId>,
    /// The price sold for annual billing, if the plan is sold annually.
    pub yearly: Option<stripe::PriceId>,
    /// Prices no longer sold that subscribers may still be billed at. They
    /// keep the plan's entitlements, and a seat added to a subscription that
    /// already bills the plan at one of them reuses it.
    pub legacy: Vec<stripe::PriceId>,
}

impl PlanPrices {
    /// The price sold at `cadence`, if any.
    pub fn sold_at(&self, cadence: BillingCadence) -> Option<&stripe::PriceId> {
        match cadence {
            BillingCadence::Month => self.monthly.as_ref(),
            BillingCadence::Year => self.yearly.as_ref(),
            BillingCadence::Day | BillingCadence::Week => None,
        }
    }

    /// Whether `price_id` bills this plan, sold or legacy.
    pub fn contains(&self, price_id: &str) -> bool {
        self.monthly
            .iter()
            .chain(&self.yearly)
            .chain(&self.legacy)
            .any(|price| price.as_str() == price_id)
    }

    fn all(&self) -> impl Iterator<Item = &stripe::PriceId> {
        self.monthly.iter().chain(&self.yearly).chain(&self.legacy)
    }
}

/// The Stripe price ids behind each plan's per-seat subscription item.
#[derive(Debug, Clone)]
pub struct SeatPrices {
    /// Premium seat prices; Premium is always sold monthly.
    pub premium: PlanPrices,
    /// Business seat prices, empty until the plan is sold.
    pub business: PlanPrices,
    /// Max seat prices, empty until the plan is sold.
    pub max: PlanPrices,
}

impl SeatPrices {
    /// Every plan's prices.
    pub fn of(&self, plan: SeatPlan) -> &PlanPrices {
        match plan {
            SeatPlan::Premium => &self.premium,
            SeatPlan::Business => &self.business,
            SeatPlan::Max => &self.max,
        }
    }

    /// The price a new seat on `plan` is sold at for a subscription billed
    /// every `cadence`.
    pub fn price_id(
        &self,
        plan: SeatPlan,
        cadence: BillingCadence,
    ) -> Result<&stripe::PriceId, CustomerError> {
        self.of(plan)
            .sold_at(cadence)
            .ok_or(CustomerError::PlanUnavailable(plan))
    }

    /// Whether `plan` is sold at any billing cadence.
    pub fn is_sold(&self, plan: SeatPlan) -> bool {
        let prices = self.of(plan);
        prices.monthly.is_some() || prices.yearly.is_some()
    }

    /// Which plan a subscription item's price belongs to, if any.
    pub fn plan_for_price(&self, price_id: &str) -> Option<SeatPlan> {
        SeatPlan::ALL
            .into_iter()
            .find(|plan| self.of(*plan).contains(price_id))
    }

    /// The plan whose entitlements a personal subscriber on `price_id`
    /// holds: a seat price's plan, or Premium for a
    /// [`LEGACY_PREMIUM_PRICE_IDS`] price. Only roles use it; seat billing,
    /// plan changes and AI plans keep [`Self::plan_for_price`].
    pub fn entitlement_plan(&self, price_id: &str) -> Option<SeatPlan> {
        self.plan_for_price(price_id).or_else(|| {
            LEGACY_PREMIUM_PRICE_IDS
                .contains(&price_id)
                .then_some(SeatPlan::Premium)
        })
    }

    /// Every price that carries a seat item.
    pub fn all(&self) -> Vec<stripe::PriceId> {
        SeatPlan::ALL
            .into_iter()
            .flat_map(|plan| self.of(plan).all().cloned())
            .collect()
    }
}

/// A change to the quantity of one price's item on a subscription. Items
/// other than seats (computers) are keyed by price alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemQuantityChange {
    /// The Stripe price whose item changes.
    pub price_id: stripe::PriceId,
    /// Added to the item's quantity: a new item when the price is absent,
    /// removed when the quantity reaches zero.
    pub delta: i64,
}

/// One subscription item, as the billing provider reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionItemView {
    /// The item.
    pub id: stripe::SubscriptionItemId,
    /// The price it bills.
    pub price_id: stripe::PriceId,
    /// How many of the price it bills.
    pub quantity: u64,
    /// The `computer_id` metadata on the item, or else on its price.
    pub computer_id: Option<String>,
}

/// The credit note that undid a computer's purchase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComputerPurchaseCredit {
    /// The credit note on the purchase's invoice.
    pub credit_note: stripe::CreditNoteId,
    /// The card refund it made; `None` when the invoice was paid from the
    /// team's credit balance, which the note restores instead.
    pub refund: Option<stripe::RefundId>,
}

/// What removing one subscription item did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemRemoval {
    /// The item was removed.
    Removed,
    /// The item (or its subscription) was already gone.
    AlreadyGone,
}

/// How an item change whose outcome was never learned ended for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemChangeSettlement {
    /// The change reached the subscription.
    Applied,
    /// The change never reached the subscription and never will: its
    /// receipt is abandoned, so no replay can send it.
    NotApplied,
}

/// Where an item change stands, from its durable receipt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemChangeStatus {
    /// Sent, outcome not known yet; the next guarded change settles it.
    Pending,
    /// The change reached the subscription.
    Applied,
    /// The change was refused or abandoned and is never sent again.
    NotApplied,
}

/// How an item change bills the part of the period already paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemProration {
    /// Invoice the prorated difference now: an addition is charged for the
    /// rest of the period at once.
    #[default]
    InvoiceNow,
    /// No proration: a removal stops billing without crediting unused time.
    NoProration,
}

/// How often a subscription or recurring price bills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BillingCadence {
    /// Daily.
    Day,
    /// Weekly.
    Week,
    /// Monthly.
    Month,
    /// Yearly.
    Year,
}

/// The billing terms of a subscription.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionTerms {
    /// When the current billing period ends.
    pub current_period_end: DateTime<Utc>,
    /// How often the subscription bills.
    pub interval: BillingCadence,
    /// ISO currency code, lowercase.
    pub currency: String,
    /// The subscription is in a trial.
    pub trialing: bool,
}

/// A subscription's terms and the card it charges, from one read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentTerms {
    /// Period end, interval, currency and trial.
    pub terms: SubscriptionTerms,
    /// The subscription's default card, else the customer's invoice default;
    /// `None` when there is none or the method is not a card.
    pub card: Option<PaymentCard>,
    /// The customer's credit balance, in the currency's smallest unit (0 or
    /// more): Stripe applies it to an invoice before charging the card.
    pub credit: i64,
}

/// A card as a buyer recognizes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentCard {
    /// Card network.
    pub brand: CardBrand,
    /// Last four digits.
    pub last4: String,
}

/// A card network, as Stripe names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum CardBrand {
    /// American Express.
    Amex,
    /// Diners Club.
    Diners,
    /// Discover.
    Discover,
    /// eftpos Australia.
    EftposAu,
    /// JCB.
    Jcb,
    /// Mastercard.
    Mastercard,
    /// UnionPay.
    Unionpay,
    /// Visa.
    Visa,
    /// A network Stripe itself doesn't know.
    Unknown,
}

/// What adding one item of `price_id` would invoice now: the prorated rest
/// of the current period, less discounts, plus tax not included in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProratedCharge {
    /// The added price.
    pub price_id: stripe::PriceId,
    /// In the currency's smallest unit.
    pub amount: i64,
}

/// What a Stripe price charges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceInfo {
    /// Per unit, in the currency's smallest unit.
    pub amount: i64,
    /// ISO currency code, lowercase.
    pub currency: String,
    /// `None` for a one-time price.
    pub interval: Option<BillingCadence>,
}

/// Request body for `PATCH /team/members/{member_user_id}/plan`.
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct PatchTeamMemberPlanRequest {
    /// The plan to bill the member's seat at from now on.
    pub plan: SeatPlan,
}

/// The team member struct
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct TeamMember<'a> {
    /// The id of the team
    pub team_id: uuid::Uuid,
    /// The user id of the team member
    #[cfg_attr(feature = "axum", schema(value_type = String))]
    pub user_id: MacroUserIdStr<'a>,
    /// The role of the team member
    pub role: TeamRole,
    /// The paid plan the member's seat is billed at. Meaningful on paying
    /// and enterprise teams; free-team members carry the default.
    pub plan: SeatPlan,
}

impl TeamMember<'_> {
    /// Detach the member from any borrowed user id.
    pub fn into_owned(self) -> TeamMember<'static> {
        TeamMember {
            team_id: self.team_id,
            user_id: self.user_id.into_owned(),
            role: self.role,
            plan: self.plan,
        }
    }
}

/// A team with its members
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct TeamWithMembers {
    /// The team
    pub team: Team,
    /// The members of the team
    pub members: Vec<TeamMember<'static>>,
    /// Current effective CRM access for each member, independent of mailbox consent.
    pub crm_member_access: HashMap<String, bool>,
    /// Provider-confirmed pending seat changes, keyed by member user ID.
    /// Empty when no changes apply to this viewer; absent when the lookup fails.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheduled_seat_plans: Option<HashMap<String, ScheduledSeatPlan>>,
}

/// Current and invited members for a team.
#[derive(Debug, Clone, serde::Serialize)]
pub struct TeamMembers {
    /// Current accepted members of the team.
    pub members: Vec<TeamMember<'static>>,
    /// Pending invites for the team.
    pub invited: Vec<TeamInviteDetails>,
}

/// Request body for `PATCH /team/crm`.
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct PatchTeamCrmSettingsRequest {
    /// Legacy compatibility flag. True is a no-op; false is rejected.
    pub enabled: bool,
    /// Retained for compatibility and ignored. Email backfill requires
    /// each member's explicit consent through CRM email privacy settings.
    #[serde(default = "default_crm_backfill")]
    #[cfg_attr(feature = "axum", schema(default = true))]
    pub backfill: bool,
}

fn default_crm_backfill() -> bool {
    true
}

/// Compatibility response for `PATCH /team/crm`. Record access follows member
/// permissions; this endpoint does not enroll mailboxes or backfill emails.
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct PatchTeamCrmSettingsResponse {
    /// Always true: CRM records are available to team members.
    pub enabled: bool,
    /// Always false: the legacy command does not change availability.
    pub changed: bool,
    /// Always zero: mailbox contributions require individual consent.
    pub backfill_enqueued: usize,
    /// Always zero: this endpoint does not enqueue backfills.
    pub backfill_failed: usize,
}

/// Detailed information about a team invite
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct TeamInviteDetails {
    /// The invite id
    pub id: uuid::Uuid,
    /// The invited email
    pub email: String,
    /// The team id
    pub team_id: uuid::Uuid,
    /// The role being invited as
    pub team_role: TeamRole,
    /// The user who sent the invitation
    pub invited_by: String,
    /// When the invite was created
    pub created_at: DateTime<Utc>,
    /// When the invite was last sent
    pub last_sent_at: DateTime<Utc>,
    /// Whether the invite creates an agent account
    pub is_agent: bool,
}

/// Deserializes an optional field while preserving explicit `null` values.
fn double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: serde::Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    serde::Deserialize::deserialize(deserializer).map(Some)
}

/// Request to update a team
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct PatchTeamRequest {
    /// The new name for the team
    pub name: Option<String>,
    /// The new slug for the team. This is normalized to SCREAMING_SNAKE_CASE.
    pub slug: Option<String>,
    /// Change one member's CRM access. Admins and owners always retain access.
    pub member_crm_access: Option<PatchTeamMemberCrmAccess>,
    /// Role updates to apply to team users
    pub user_role_updates: Option<Vec<PatchTeamUserRole>>,
    /// The default link-share scope for items owned by the team. Omit to
    /// leave unchanged or pass `null` to default to link sharing off.
    #[serde(default, deserialize_with = "double_option")]
    pub default_link_share: Option<Option<LinkShare>>,
    /// The interface language for the team's members. Omit to leave
    /// unchanged or pass `null` to let each member's browser decide.
    #[serde(default, deserialize_with = "double_option")]
    pub language: Option<Option<Language>>,
}

/// Request to update the team plan
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct PatchTeamPlanRequest {
    /// The new team plan
    pub team_plan: TeamPlan,
}

/// An administrator's change to one member's CRM access.
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct PatchTeamMemberCrmAccess {
    /// The current member to update.
    #[cfg_attr(feature = "axum", schema(value_type = String))]
    pub user_id: MacroUserIdStr<'static>,
    /// Whether the member may use CRM records and team-shared pipelines.
    pub enabled: bool,
}

/// Request to update a team user's role
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct PatchTeamUserRole {
    /// The team user you are updating
    #[cfg_attr(feature = "axum", schema(value_type = String))]
    pub team_user_id: MacroUserIdStr<'static>,
    /// The new role of the team user
    pub role: TeamRole,
}

/// Team checkout session metadata
#[derive(Debug, Default, serde::Deserialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct TeamCheckoutSessionMetadata {
    /// Google Analytics client ID for conversion tracking
    pub ga_client_id: Option<String>,
    /// Meta (Facebook) browser ID from _fbp cookie
    pub fbp: Option<String>,
    /// Meta (Facebook) click ID from _fbc cookie
    pub fbc: Option<String>,
}

/// Team checkout session request
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct TeamCheckoutSessionRequest {
    /// The URL to redirect to on successful checkout
    pub success_url: String,
    /// The URL to redirect to if checkout is cancelled
    pub cancel_url: String,
    /// Optional discount/promo code to apply
    pub discount: Option<String>,
    /// Tracking metadata for conversion attribution
    #[serde(default)]
    pub metadata: TeamCheckoutSessionMetadata,
    /// The team plan the user wants to purchase for their team
    pub team_plan: TeamPlan,
}

// Teams may not enable automatic domain joining for generic domains — a
// match on e.g. `gmail.com` would auto-join complete strangers to the
// team. The list lives in its own crate so lightweight consumers (the
// onboarding flow's team suggestion) share the same judgment.
pub use generic_email_domains::{GENERIC_EMAIL_DOMAINS, is_generic_email_domain};

/// The Team struct
#[derive(Debug, Clone, serde::Serialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
pub struct Team {
    pub(crate) id: uuid::Uuid,
    pub(crate) name: String,
    pub(crate) slug: String,
    #[cfg_attr(feature = "axum", schema(value_type = String))]
    pub(crate) owner_id: MacroUserIdStr<'static>,
    /// CRM record availability, always true for teams. This compatibility
    /// field does not indicate whether any mailbox contributes emails.
    pub(crate) crm_enabled: bool,
    /// The email domain whose users may join this team without an invite,
    /// once they accept it (None when domain joining is off).
    pub(crate) auto_join_domain: Option<String>,
    /// Whether this team is on an enterprise license. Enterprise teams are
    /// billed out-of-band; membership changes skip all Stripe subscription
    /// bookkeeping (no seat counts, no subscription backfill, no paying check).
    pub(crate) enterprise: bool,
    /// Whether non-admin members may invite users to the team. Defaults to
    /// true; admins can turn it off so only admins/owners may invite.
    pub(crate) allow_non_admin_invites: bool,
    /// The default link-share scope applied when items owned by the team are
    /// shared via link without an explicit choice. `None` means link sharing
    /// is off by default. Defaults to [`LinkShare::Team`].
    pub(crate) default_link_share: Option<LinkShare>,
    /// The interface language for the team's members, unless a member picks
    /// their own. `None` lets each member's browser decide.
    pub(crate) language: Option<Language>,
}

impl Team {
    /// Creates a new Team. New teams start without an auto-join domain;
    /// it is toggled on later via the auto-join domain endpoint.
    pub fn new(
        id: uuid::Uuid,
        name: String,
        slug: String,
        owner_id: MacroUserIdStr<'static>,
        crm_enabled: bool,
        enterprise: bool,
    ) -> Self {
        Self {
            id,
            name,
            slug,
            owner_id,
            crm_enabled,
            auto_join_domain: None,
            enterprise,
            allow_non_admin_invites: true,
            default_link_share: Some(LinkShare::Team),
            language: None,
        }
    }
}

impl Team {
    /// The id of the team
    pub fn id(&self) -> &uuid::Uuid {
        &self.id
    }

    /// The name of the team
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The slug of the team
    pub fn slug(&self) -> &str {
        &self.slug
    }

    /// The owner id of the team
    pub fn owner_id(&self) -> &str {
        self.owner_id.as_ref()
    }

    /// CRM record availability, independent of email contribution consent.
    pub fn crm_enabled(&self) -> bool {
        self.crm_enabled
    }

    /// The team's auto-join domain, when automatic domain joining is enabled
    pub fn auto_join_domain(&self) -> Option<&str> {
        self.auto_join_domain.as_deref()
    }

    /// Whether this team is on an enterprise license
    pub fn enterprise(&self) -> bool {
        self.enterprise
    }

    /// Whether non-admin members may invite users to the team
    pub fn allow_non_admin_invites(&self) -> bool {
        self.allow_non_admin_invites
    }

    /// The default link-share scope for items owned by the team, or `None`
    /// when link sharing is off by default
    pub fn default_link_share(&self) -> Option<LinkShare> {
        self.default_link_share
    }

    /// The interface language for the team's members, or `None` when each
    /// member's browser decides.
    pub fn language(&self) -> Option<Language> {
        self.language
    }
}

/// Request to create a new team
pub struct CreateTeamRequest {
    name: String,
}

impl CreateTeamRequest {
    /// Creates a new CreateTeamRequest
    pub fn new(name: String) -> Self {
        Self { name }
    }

    /// The name of the team
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// The team invite struct
#[derive(Debug, Clone)]
pub struct TeamInvite<'a> {
    /// The team id
    pub team_id: uuid::Uuid,
    /// The team invite id
    pub team_invite_id: uuid::Uuid,
    /// The email of the user
    pub email: Email<Lowercase<'a>>,
    /// Whether the invite creates an agent account
    pub is_agent: bool,
}

impl TeamInvite<'static> {
    /// Converts the team invite to a statically allocated team invite
    pub fn into_owned(&self) -> TeamInvite<'static> {
        TeamInvite {
            team_id: self.team_id,
            team_invite_id: self.team_invite_id,
            email: self.email.to_owned(),
            is_agent: self.is_agent,
        }
    }
}

/// An unanswered team invite whose reminder email is due, claimed by the
/// reminder sweep. Claiming already counted the reminder as sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueInviteReminder {
    /// The team invite id
    pub team_invite_id: uuid::Uuid,
    /// The team id
    pub team_id: uuid::Uuid,
    /// The team name
    pub team_name: String,
    /// The invited email
    pub email: String,
    /// The user who sent the invitation
    pub invited_by: String,
    /// Which reminder this is, starting at 1
    pub reminder_number: u8,
    /// Whether the team is an enterprise team
    pub enterprise: bool,
    /// Whether the team is in good standing
    pub paying: bool,
    /// Whether the team has a subscription
    pub has_subscription: bool,
    /// Whether the invite creates an agent account
    pub is_agent: bool,
}

/// Snapshot of a team invite before it is accepted.
#[derive(Debug, Clone)]
pub struct TeamInviteSnapshot<'a> {
    /// The invite id
    pub id: uuid::Uuid,
    /// The team id
    pub team_id: uuid::Uuid,
    /// The invited email
    pub email: Email<Lowercase<'a>>,
    /// The role being invited as
    pub team_role: TeamRole,
    /// The user who sent the invitation
    pub invited_by: MacroUserIdStr<'a>,
    /// When the invite was created
    pub created_at: DateTime<Utc>,
    /// When the invite was last sent
    pub last_sent_at: DateTime<Utc>,
    /// Whether the invite creates an agent account
    pub is_agent: bool,
}

/// Deleted membership state retained for compensation after a failed removal.
#[derive(Debug, Clone)]
pub struct RemovedTeamMember<'a> {
    /// Membership identity, role and billing plan at deletion.
    pub member: TeamMember<'a>,
    /// Stored preference, including a denial masked by an administrative role.
    pub crm_access: bool,
}

/// Result of accepting a team invite, including the data needed to roll it back.
#[derive(Debug, Clone)]
pub struct AcceptedTeamInvite<'a> {
    /// The accepted team member
    pub member: TeamMember<'a>,
    /// Snapshot of the invite before it was accepted
    pub invite: TeamInviteSnapshot<'a>,
}

#[cfg(test)]
mod test;
/// A seat's future plan in the subscription's currently attached schedule.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ScheduledSeatPlan {
    /// Plan that takes effect at renewal.
    pub plan: SeatPlan,
    /// Provider-confirmed time when the future phase starts.
    pub effective_at: chrono::DateTime<chrono::Utc>,
}

/// What happened when a user joined a team without an email invite.
#[derive(Debug, Clone)]
pub enum DirectJoinOutcome {
    /// The user joined the team.
    Joined(TeamMember<'static>),
    /// The user was already on the team, so nothing changed.
    AlreadyMember {
        /// The team the user is on.
        team_id: uuid::Uuid,
    },
}

impl DirectJoinOutcome {
    /// The team the user joined or was already on.
    pub fn team_id(&self) -> uuid::Uuid {
        match self {
            Self::Joined(member) => member.team_id,
            Self::AlreadyMember { team_id } => *team_id,
        }
    }
}
