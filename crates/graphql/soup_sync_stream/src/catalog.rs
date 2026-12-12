//! The lanes each pass runs, in load order ("Load order" in
//! `docs/architecture/streamed-cache-sync.md`), with their queries and first
//! inputs. A lane's id names its saved state in the client's cache, and its
//! operation name is what the cache's projections check (a `SoupBackfill…`
//! page must carry complete rows), so keep both when changing a lane.

#[cfg(test)]
mod test;

use chrono::{DateTime, TimeDelta, Utc};
use graphql_soup_filter_input::{
    GraphqlCalendarEventLiteral, GraphqlCallLiteral, GraphqlChannelLiteral,
    GraphqlChannelThreadLiteral, GraphqlChatExpr, GraphqlChatLiteral, GraphqlCrmCompanyLiteral,
    GraphqlCrmContactExpr, GraphqlCrmContactLiteral, GraphqlDateLiteral, GraphqlDocumentExpr,
    GraphqlDocumentLiteral, GraphqlDocumentSubType, GraphqlEmailExpr, GraphqlEmailFilterAst,
    GraphqlEmailLiteral, GraphqlEmailView, GraphqlEntityFilterAst as Filters,
    GraphqlForeignEntityLiteral, GraphqlInitiativeLiteral, GraphqlProjectExpr,
    GraphqlProjectLiteral, GraphqlSharedEmailFilter, GraphqlSimpleSortMethod as Sort,
};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::calendar::iso_instant;
use crate::lane::PageBudget;

/// Items per hydrate page: Soup's maximum, as streaming has no round trip
/// per page.
const HYDRATE_PAGE: u32 = 500;
/// Threads per email-content page, each with its first
/// [`EMAIL_CONTENT_MESSAGES`]. 200 threads keep a page near half a second of
/// server time for large mailboxes.
const EMAIL_CONTENT_PAGE: u32 = 200;
/// Messages per thread the email-content lane's document asks for.
const EMAIL_CONTENT_MESSAGES: u32 = 20;
/// Items per ID-list page.
const MEMBERSHIP_PAGE: u32 = 500;
/// Occurrences per calendar page.
pub(crate) const CALENDAR_PAGE: u32 = 2_000;
const DOCUMENTS_RECENT_MAX_ITEMS: u32 = 1_000;
const EMAIL_OLDER_MAX_ITEMS: u32 = 10_000;
const EMAIL_RECENT_DAYS: i64 = 60;
const EMAIL_OLDER_DAYS: i64 = 365;
const EMAIL_CONTENT_DAYS: i64 = 30;
/// Shared threads: important ones from 90 days, the rest from 30.
const SHARED_EMAIL_WINDOWS: [EmailWindow; 2] = [
    EmailWindow {
        important: Some(true),
        days: 90,
    },
    EmailWindow {
        important: Some(false),
        days: 30,
    },
];
const CALENDAR_NEAR_MONTHS: u32 = 2;
const CALENDAR_FAR_MONTHS: u32 = 12;
/// The id no entity has: a filter on it leaves its Soup branch out.
const EXCLUDED_ENTITY_ID: &str = "00000000-0000-0000-0000-000000000000";

/// One of the sync's passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum Pass {
    /// What the app needs to filter and show lists locally, in one stream.
    First,
    /// Everything else, in streams of limited size.
    Second,
}

/// A lane of a pass.
pub(crate) enum LaneSpec {
    Soup(SoupLaneSpec),
    /// Calendar windows from the client's coverage gaps, nearest month first.
    Calendar {
        id_prefix: &'static str,
        months: u32,
    },
}

/// A Soup-paged lane before saved state picks its variables.
pub(crate) struct SoupLaneSpec {
    pub(crate) id: &'static str,
    pub(crate) query: &'static LaneQuery,
    /// What the lane runs for a client that sends no document for `query`:
    /// the operation builds before `query` existed send instead.
    pub(crate) older_query: Option<&'static LaneQuery>,
    /// The first page's `initial` input of a pass started at the given time.
    pub(crate) input: fn(DateTime<Utc>) -> LaneInput,
    pub(crate) kind: SoupLaneKind,
    pub(crate) max_items: Option<u32>,
    /// What each page may load.
    pub(crate) budget: PageBudget,
}

/// What the cache does with a Soup lane's pages, and how the lane starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SoupLaneKind {
    /// Writes its pages; resumes an unfinished pass and, once a pass
    /// completed, catches up on changes since its watermark.
    Hydrate,
    /// Writes its pages, listed in full every run: never resumed, never
    /// narrowed to changes.
    HydrateWhole,
    /// An ID listing authoritative for these lanes' members. Always listed
    /// in full.
    Membership(&'static [&'static str]),
}

impl SoupLaneKind {
    /// The lane resumes an unfinished pass and catches up from its
    /// watermark; the others start fresh every run.
    pub(crate) fn resumes(self) -> bool {
        matches!(self, Self::Hydrate)
    }
}

/// Whether a membership listing of `scopes` that finds a record none of them
/// delivered should have the client fetch those lanes again in this run.
/// Not when every scope is listed whole every run: the record arrives with
/// the next run's listing anyway, and fetching again would rerun the pass.
pub(crate) fn listing_refetches(scopes: &[&str]) -> bool {
    let whole = every_lane()
        .filter_map(|spec| match spec {
            LaneSpec::Soup(spec) if spec.kind == SoupLaneKind::HydrateWhole => Some(spec.id),
            LaneSpec::Soup(_) | LaneSpec::Calendar { .. } => None,
        })
        .collect::<Vec<_>>();
    !scopes.iter().all(|scope| whole.contains(scope))
}

/// Whether a membership listing reads lane `id`'s members, so its pages
/// record them. Listings of either pass count: a first-pass listing scopes
/// second-pass lanes.
pub(crate) fn lane_has_members(id: &str) -> bool {
    every_lane().any(|spec| match spec {
        LaneSpec::Soup(SoupLaneSpec {
            kind: SoupLaneKind::Membership(scopes),
            ..
        }) => scopes.contains(&id),
        LaneSpec::Soup(_) | LaneSpec::Calendar { .. } => false,
    })
}

/// The lanes of both passes.
fn every_lane() -> impl Iterator<Item = LaneSpec> {
    [first_pass(), second_pass()].into_iter().flatten()
}

/// Email threads updated within `days`, of one importance or any.
struct EmailWindow {
    important: Option<bool>,
    days: i64,
}

/// A lane query: the operation a lane runs and what the client's cache
/// requires of its pages.
///
/// The client sends the operation's document with the request (its own
/// field selection, which its cache schema knows); the server picks the
/// lanes, their inputs and their order. The cache chooses its requirements
/// by operation name (`soup_filter_cache_adapter::backfill_requirements`),
/// native apps already shipped included, so an operation keeps its name once
/// a lane runs it. The adapter's tests compare every query here with what the
/// cache does.
#[derive(Debug)]
pub struct LaneQuery {
    /// The operation the lane runs.
    pub operation: &'static str,
    /// The cache refuses a page with a row lacking a required projection.
    pub complete_projections: bool,
    /// The cache refuses a page with an incomplete property projection.
    pub complete_properties: bool,
}

impl LaneQuery {
    const fn new(operation: &'static str) -> Self {
        Self {
            operation,
            complete_projections: false,
            complete_properties: false,
        }
    }

    /// Rows with every projection the cache's local filtering needs.
    const fn complete_rows(self) -> Self {
        Self {
            complete_projections: true,
            ..self
        }
    }

    /// Complete property projections too.
    const fn complete_properties(self) -> Self {
        Self {
            complete_properties: true,
            ..self
        }
    }
}

const CHANNELS_QUERY: LaneQuery = LaneQuery::new("SoupBackfillSyncChannels").complete_rows();
/// The channel list with each channel's outside members, which channel name
/// search reads.
const CHANNELS_WITH_MEMBERS_QUERY: LaneQuery =
    LaneQuery::new("SoupBackfillSyncChannelsWithMembers").complete_rows();
/// Task and document rows with only what lists render, filter, sort and
/// group by ("Minimal fields").
const MINIMAL_ROWS_QUERY: LaneQuery = LaneQuery::new("SoupBackfillSyncMinimalRows").complete_rows();
const SOUP_BACKFILL_QUERY: LaneQuery = LaneQuery::new("SoupBackfill")
    .complete_rows()
    .complete_properties();
const SOUP_MAIL_BACKFILL_QUERY: LaneQuery =
    LaneQuery::new("SoupMailBackfill").complete_properties();
const CRM_CONTACTS_QUERY: LaneQuery = LaneQuery::new("CrmContacts");
/// Every membership listing's records.
const IDS_QUERY: LaneQuery = LaneQuery::new("SoupSyncIds");
/// Calendar windows' query.
pub(crate) const CALENDAR_QUERY: LaneQuery = LaneQuery::new("CalendarOccurrences");

/// Every query a lane runs.
pub const LANE_QUERIES: &[&LaneQuery] = &[
    &CHANNELS_QUERY,
    &CHANNELS_WITH_MEMBERS_QUERY,
    &MINIMAL_ROWS_QUERY,
    &SOUP_BACKFILL_QUERY,
    &SOUP_MAIL_BACKFILL_QUERY,
    &CRM_CONTACTS_QUERY,
    &IDS_QUERY,
    &CALENDAR_QUERY,
];

const TASKS: &str = "tasks";
const TASK_PROJECTS: &str = "task-projects";
const CHANNELS: &str = "channels";
const DOCUMENTS_RECENT: &str = "documents-recent";
const DOCUMENTS_REST: &str = "documents-rest";
const TASKS_DETAILS: &str = "tasks-details";
const DOCUMENTS_DETAILS: &str = "documents-details";
const EMAIL_SHARED: &str = "email-shared";
const CRM_COMPANIES: &str = "crm-companies";
const CRM_CONTACTS: &str = "crm-contacts";

/// The pass's lanes, in load order.
pub(crate) fn lane_specs(pass: Pass) -> Vec<LaneSpec> {
    match pass {
        Pass::First => first_pass(),
        Pass::Second => second_pass(),
    }
}

fn soup_hydrate(
    id: &'static str,
    query: &'static LaneQuery,
    input: fn(DateTime<Utc>) -> LaneInput,
) -> SoupLaneSpec {
    SoupLaneSpec {
        id,
        query,
        input,
        older_query: None,
        kind: SoupLaneKind::Hydrate,
        max_items: None,
        budget: PageBudget::Operation,
    }
}

fn hydrate_lane(
    id: &'static str,
    query: &'static LaneQuery,
    input: fn(DateTime<Utc>) -> LaneInput,
) -> LaneSpec {
    LaneSpec::Soup(soup_hydrate(id, query, input))
}

fn ids_lane(
    id: &'static str,
    query: &'static LaneQuery,
    input: fn(DateTime<Utc>) -> LaneInput,
    scopes: &'static [&'static str],
) -> LaneSpec {
    LaneSpec::Soup(SoupLaneSpec {
        kind: SoupLaneKind::Membership(scopes),
        ..soup_hydrate(id, query, input)
    })
}

fn first_pass() -> Vec<LaneSpec> {
    vec![
        // The small, app-wide channel list (mentions, sharing, names) comes
        // first. It has no "changed since" filter, and joining a channel need
        // not change a timestamp, so it is listed in full every run. Contacts
        // are not a lane: the app's contact directory backfill keeps them.
        LaneSpec::Soup(SoupLaneSpec {
            kind: SoupLaneKind::HydrateWhole,
            older_query: Some(&CHANNELS_QUERY),
            ..soup_hydrate(CHANNELS, &CHANNELS_WITH_MEMBERS_QUERY, |_| channels_input())
        }),
        // Project chips answer from these records once the lane completed.
        hydrate_lane(TASK_PROJECTS, &SOUP_BACKFILL_QUERY, |_| {
            rows(task_project_filters(), Sort::ViewedUpdated, HYDRATE_PAGE)
        }),
        // Shared threads, both windows, refreshed in full every run;
        // `email-shared-ids` reconciles the scope.
        LaneSpec::Soup(SoupLaneSpec {
            kind: SoupLaneKind::HydrateWhole,
            ..soup_hydrate(EMAIL_SHARED, &SOUP_MAIL_BACKFILL_QUERY, |now| {
                with_email_recency(
                    email_rows(shared_email_filters(), HYDRATE_PAGE),
                    &SHARED_EMAIL_WINDOWS,
                    now,
                )
            })
        }),
        hydrate_lane("email-recent", &SOUP_MAIL_BACKFILL_QUERY, |now| {
            mail_rows(EMAIL_RECENT_DAYS, HYDRATE_PAGE, now)
        }),
        LaneSpec::Calendar {
            id_prefix: "calendar-near",
            months: CALENDAR_NEAR_MONTHS,
        },
        LaneSpec::Soup(SoupLaneSpec {
            max_items: Some(DOCUMENTS_RECENT_MAX_ITEMS),
            ..soup_hydrate(DOCUMENTS_RECENT, &MINIMAL_ROWS_QUERY, |_| {
                rows(document_filters(), Sort::ViewedUpdated, HYDRATE_PAGE)
            })
        }),
        // Every task, minimal rows (the details follow in the second pass).
        // The largest first-pass lane, so it runs after the lanes the app
        // shows first.
        hydrate_lane(TASKS, &MINIMAL_ROWS_QUERY, |_| {
            rows(task_filters(), Sort::UpdatedAt, HYDRATE_PAGE)
        }),
        // ID scans sort by creation, which never changes mid-scan, so a
        // moving row cannot be missed and then deleted. The scopes name every
        // lane that hydrates the listed records, details included: a listed
        // record none of them delivered (an old one newly shared) clears all
        // their watermarks, so each fetches it.
        ids_lane(
            "tasks-ids",
            &IDS_QUERY,
            |_| rows(task_filters(), Sort::CreatedAt, MEMBERSHIP_PAGE),
            &[TASKS, TASKS_DETAILS],
        ),
        // A project deleted or no longer shared leaves the cache, so a chip
        // answered from it cannot outlive the viewer's access.
        ids_lane(
            "task-projects-ids",
            &IDS_QUERY,
            |_| rows(task_project_filters(), Sort::CreatedAt, MEMBERSHIP_PAGE),
            &[TASK_PROJECTS],
        ),
        ids_lane(
            "channels-ids",
            &IDS_QUERY,
            |_| rows(channel_filters(), Sort::CreatedAt, MEMBERSHIP_PAGE),
            &[CHANNELS],
        ),
        ids_lane(
            "documents-ids",
            &IDS_QUERY,
            |_| rows(document_filters(), Sort::CreatedAt, MEMBERSHIP_PAGE),
            &[DOCUMENTS_RECENT, DOCUMENTS_REST, DOCUMENTS_DETAILS],
        ),
        // CRM's creation order is a record's first interaction, which only
        // ever moves earlier, so a newest-first scan cannot miss a record
        // either. A company or person made private, archived or merged away
        // leaves a teammate's cache here when its realtime removal was missed.
        ids_lane(
            "crm-companies-ids",
            &IDS_QUERY,
            |_| rows(crm_company_filters(), Sort::CreatedAt, MEMBERSHIP_PAGE),
            &[CRM_COMPANIES],
        ),
        ids_lane(
            "crm-contacts-ids",
            &IDS_QUERY,
            |_| crm_contacts_input(Sort::CreatedAt, MEMBERSHIP_PAGE),
            &[CRM_CONTACTS],
        ),
        // Every shared thread, not only the windows: a delivered thread is
        // deleted only once it is no longer shared with the viewer.
        ids_lane(
            "email-shared-ids",
            &IDS_QUERY,
            |_| rows(shared_email_filters(), Sort::CreatedAt, MEMBERSHIP_PAGE),
            &[EMAIL_SHARED],
        ),
    ]
}

fn second_pass() -> Vec<LaneSpec> {
    vec![
        // Core entities except documents and tasks (their own lanes), plus
        // foreign entities.
        hydrate_lane("core-rest", &SOUP_BACKFILL_QUERY, |_| {
            rows(core_rest_filters(), Sort::ViewedUpdated, HYDRATE_PAGE)
        }),
        hydrate_lane(CRM_COMPANIES, &SOUP_BACKFILL_QUERY, |_| {
            rows(crm_company_filters(), Sort::ViewedUpdated, HYDRATE_PAGE)
        }),
        hydrate_lane(DOCUMENTS_REST, &MINIMAL_ROWS_QUERY, |_| {
            rows(document_filters(), Sort::ViewedUpdated, HYDRATE_PAGE)
        }),
        LaneSpec::Calendar {
            id_prefix: "calendar-far",
            months: CALENDAR_FAR_MONTHS,
        },
        LaneSpec::Soup(SoupLaneSpec {
            max_items: Some(EMAIL_OLDER_MAX_ITEMS),
            ..soup_hydrate("email-older", &SOUP_MAIL_BACKFILL_QUERY, |now| {
                mail_rows(EMAIL_OLDER_DAYS, HYDRATE_PAGE, now)
            })
        }),
        hydrate_lane(CRM_CONTACTS, &CRM_CONTACTS_QUERY, |_| {
            crm_contacts_input(Sort::UpdatedAt, HYDRATE_PAGE)
        }),
        hydrate_lane(TASKS_DETAILS, &SOUP_BACKFILL_QUERY, |_| {
            rows(task_filters(), Sort::UpdatedAt, HYDRATE_PAGE)
        }),
        LaneSpec::Soup(SoupLaneSpec {
            max_items: Some(DOCUMENTS_RECENT_MAX_ITEMS),
            ..soup_hydrate(DOCUMENTS_DETAILS, &SOUP_BACKFILL_QUERY, |_| {
                rows(document_filters(), Sort::ViewedUpdated, HYDRATE_PAGE)
            })
        }),
        // Threads with their first message page, the one lane whose pages
        // load more email content than one GraphQL operation may.
        LaneSpec::Soup(SoupLaneSpec {
            budget: PageBudget::EmailContent {
                threads: EMAIL_CONTENT_PAGE,
                messages: EMAIL_CONTENT_PAGE * EMAIL_CONTENT_MESSAGES,
            },
            ..soup_hydrate("email-content", &SOUP_BACKFILL_QUERY, |now| {
                mail_rows(EMAIL_CONTENT_DAYS, EMAIL_CONTENT_PAGE, now)
            })
        }),
    ]
}

/// A Soup lane's first input (GraphQL `SoupInput`). Its filters are the
/// GraphQL filter input types the server parses
/// (`graphql_soup_filter_input`), so a lane can only name filter fields and
/// values that exist.
pub(crate) struct LaneInput {
    limit: u32,
    expand: Option<bool>,
    sort_method: Sort,
    email_view: Option<GraphqlEmailView>,
    filters: Filters,
}

impl LaneInput {
    /// The input as the lane's `initial` variable: absent fields left out,
    /// as GraphQL clients send them.
    pub(crate) fn to_json(&self) -> Result<Map<String, Value>, serde_json::Error> {
        let mut input = self.carried()?;
        input.insert("limit".to_owned(), Value::from(self.limit));
        input.insert(
            "sortMethod".to_owned(),
            serde_json::to_value(self.sort_method)?,
        );
        input.insert(
            "filters".to_owned(),
            without_nulls(serde_json::to_value(&self.filters)?),
        );
        Ok(input)
    }

    /// The fields every continuation of the lane carries, as a Soup
    /// `continuation` names them: `expand` and `emailView`, when set. The
    /// cursor holds the rest.
    pub(crate) fn carried(&self) -> Result<Map<String, Value>, serde_json::Error> {
        let mut carried = Map::new();
        if let Some(expand) = self.expand {
            carried.insert("expand".to_owned(), Value::Bool(expand));
        }
        if let Some(view) = self.email_view {
            carried.insert("emailView".to_owned(), serde_json::to_value(view)?);
        }
        Ok(carried)
    }
}

/// `value` without object fields whose value is null. The filter input types
/// serialize an absent option as null; GraphQL reads it as absent, but a
/// client leaves the field out, and a lane's variables (echoed on every page)
/// read as the client's own would.
fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .into_iter()
                .filter(|(_, value)| !value.is_null())
                .map(|(key, value)| (key, without_nulls(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(without_nulls).collect()),
        other => other,
    }
}

/// The id no entity has, as whichever id type the filter input uses.
fn excluded_id<I: From<&'static str>>() -> I {
    I::from(EXCLUDED_ENTITY_ID)
}

/// The email filter with this thread tree.
fn email_tree(tree: GraphqlEmailExpr) -> GraphqlEmailFilterAst {
    GraphqlEmailFilterAst {
        tree: Some(tree),
        crm_scope: None,
    }
}

fn excluded_email() -> GraphqlEmailFilterAst {
    email_tree(GraphqlEmailLiteral::ThreadId(excluded_id()).into())
}

/// The Soup branches other than email, each excluded. Every field is named,
/// so a branch Soup adds fails to compile here until the lanes decide it (an
/// absent filter includes most branches); a `None` keeps that branch's or
/// option's default, as the lanes have always run it.
fn non_email_excluded() -> Filters {
    Filters {
        favorites_only: None,
        crm_association: None,
        calendar_event_filter: Some(GraphqlCalendarEventLiteral::Id(excluded_id()).into()),
        document_filter: Some(GraphqlDocumentLiteral::Id(excluded_id()).into()),
        project_filter: Some(GraphqlProjectLiteral::ProjectIdSelf(excluded_id()).into()),
        chat_filter: Some(GraphqlChatLiteral::ChatId(excluded_id()).into()),
        email_filter: None,
        channel_filter: Some(GraphqlChannelLiteral::ChannelId(excluded_id()).into()),
        channel_thread_filter: Some(GraphqlChannelThreadLiteral::ThreadId(excluded_id()).into()),
        call_filter: Some(GraphqlCallLiteral::CallId(excluded_id()).into()),
        crm_company_filter: Some(GraphqlCrmCompanyLiteral::Id(excluded_id()).into()),
        crm_contact_filter: None,
        foreign_entity_filter: Some(GraphqlForeignEntityLiteral::Id(excluded_id()).into()),
        github_pull_request_filter: None,
        reminder_filter: None,
        agent_session_filter: None,
        initiative_filter: None,
        database_row_filter: None,
        database_filter: None,
        form_filter: None,
        properties_filter: None,
    }
}

/// Every Soup branch excluded; a lane's filter then includes its own.
fn excluded_filters() -> Filters {
    Filters {
        email_filter: Some(excluded_email()),
        ..non_email_excluded()
    }
}

fn task_subtype() -> GraphqlDocumentExpr {
    GraphqlDocumentLiteral::SubType(GraphqlDocumentSubType::Task).into()
}

fn task_filters() -> Filters {
    Filters {
        document_filter: Some(task_subtype()),
        ..excluded_filters()
    }
}

fn document_filters() -> Filters {
    Filters {
        document_filter: Some(!task_subtype()),
        ..excluded_filters()
    }
}

/// Every task project the viewer can read.
fn task_project_filters() -> Filters {
    Filters {
        initiative_filter: Some(GraphqlInitiativeLiteral::Include(true).into()),
        ..excluded_filters()
    }
}

/// Channels with no channel filter: Soup then lists the channels the viewer
/// actively takes part in.
fn channel_filters() -> Filters {
    Filters {
        channel_filter: None,
        ..excluded_filters()
    }
}

/// Every thread shared with the viewer, outside the owned and delegated inboxes.
fn shared_email_filters() -> Filters {
    Filters {
        email_filter: Some(email_tree(
            GraphqlEmailLiteral::Shared(GraphqlSharedEmailFilter::Only).into(),
        )),
        ..non_email_excluded()
    }
}

/// Visible CRM companies of the viewer's current team.
fn crm_company_filters() -> Filters {
    Filters {
        crm_company_filter: Some(GraphqlCrmCompanyLiteral::Hidden(false).into()),
        ..excluded_filters()
    }
}

/// Visible CRM contacts.
fn crm_contact_filters() -> Filters {
    Filters {
        crm_contact_filter: Some(GraphqlCrmContactExpr::and(
            GraphqlCrmContactLiteral::Hidden(false).into(),
            GraphqlCrmContactLiteral::Include(true).into(),
        )),
        ..excluded_filters()
    }
}

/// Every field named, as in [`non_email_excluded`]; a `None` keeps the
/// branch's default.
fn core_rest_filters() -> Filters {
    Filters {
        favorites_only: None,
        crm_association: None,
        calendar_event_filter: Some(GraphqlCalendarEventLiteral::Id(excluded_id()).into()),
        document_filter: Some(GraphqlDocumentLiteral::Id(excluded_id()).into()),
        project_filter: None,
        chat_filter: None,
        email_filter: Some(excluded_email()),
        channel_filter: None,
        channel_thread_filter: Some(GraphqlChannelThreadLiteral::ThreadId(excluded_id()).into()),
        call_filter: Some(GraphqlCallLiteral::CallId(excluded_id()).into()),
        crm_company_filter: Some(GraphqlCrmCompanyLiteral::Id(excluded_id()).into()),
        crm_contact_filter: None,
        foreign_entity_filter: None,
        github_pull_request_filter: None,
        reminder_filter: None,
        agent_session_filter: None,
        initiative_filter: None,
        database_row_filter: None,
        database_filter: None,
        form_filter: None,
        properties_filter: None,
    }
}

fn rows(filters: Filters, sort_method: Sort, limit: u32) -> LaneInput {
    LaneInput {
        limit,
        expand: Some(true),
        sort_method,
        email_view: Some(GraphqlEmailView::All),
        filters,
    }
}

/// Creation order never changes mid-scan, so a channel cannot be skipped.
fn channels_input() -> LaneInput {
    LaneInput {
        limit: HYDRATE_PAGE,
        expand: Some(true),
        sort_method: Sort::CreatedAt,
        email_view: None,
        filters: channel_filters(),
    }
}

fn crm_contacts_input(sort_method: Sort, limit: u32) -> LaneInput {
    LaneInput {
        limit,
        expand: None,
        sort_method,
        email_view: None,
        filters: crm_contact_filters(),
    }
}

/// Email threads, newest message first, so each page is an ordered index
/// range ending at the recency cutoff.
fn email_rows(filters: Filters, limit: u32) -> LaneInput {
    rows(filters, Sort::UpdatedAt, limit)
}

/// Threads of every owned and delegated inbox updated within `days`.
fn mail_rows(days: i64, limit: u32, now: DateTime<Utc>) -> LaneInput {
    with_email_recency(
        email_rows(non_email_excluded(), limit),
        &[EmailWindow {
            important: None,
            days,
        }],
        now,
    )
}

/// `existing` and `narrowing` both, or `narrowing` alone.
fn and_with<E>(existing: Option<E>, narrowing: E, and: fn(E, E) -> E) -> E {
    match existing {
        Some(existing) => and(existing, narrowing),
        None => narrowing,
    }
}

/// `filters` with the email tree narrowed by `tree`.
fn and_email_tree(filters: &mut Filters, tree: GraphqlEmailExpr) {
    let email = filters
        .email_filter
        .get_or_insert_with(GraphqlEmailFilterAst::default);
    email.tree = Some(and_with(email.tree.take(), tree, GraphqlEmailExpr::and));
}

fn since(at: DateTime<Utc>) -> GraphqlDateLiteral {
    GraphqlDateLiteral::Gte(iso_instant(at))
}

/// Restricts email threads to those matching any window. In the ALL view an
/// email's `updatedAt` is its latest non-spam message's time.
fn with_email_recency(
    mut input: LaneInput,
    windows: &[EmailWindow],
    now: DateTime<Utc>,
) -> LaneInput {
    let recency = windows
        .iter()
        .map(|window| {
            let updated: GraphqlEmailExpr =
                GraphqlEmailLiteral::UpdatedAt(since(now - TimeDelta::days(window.days))).into();
            match window.important {
                None => updated,
                Some(important) => GraphqlEmailExpr::and(
                    GraphqlEmailLiteral::Importance(important).into(),
                    updated,
                ),
            }
        })
        .reduce(GraphqlEmailExpr::or);
    if let Some(recency) = recency {
        and_email_tree(&mut input.filters, recency);
    }
    input
}

/// Narrows the entity types that filter on `updatedAt` to changes since
/// `at`; the others are fetched in full.
pub(crate) fn with_updated_since(mut input: LaneInput, at: DateTime<Utc>) -> LaneInput {
    let filters = &mut input.filters;
    filters.document_filter = Some(and_with(
        filters.document_filter.take(),
        GraphqlDocumentLiteral::UpdatedAt(since(at)).into(),
        GraphqlDocumentExpr::and,
    ));
    filters.project_filter = Some(and_with(
        filters.project_filter.take(),
        GraphqlProjectLiteral::UpdatedAt(since(at)).into(),
        GraphqlProjectExpr::and,
    ));
    filters.chat_filter = Some(and_with(
        filters.chat_filter.take(),
        GraphqlChatLiteral::UpdatedAt(since(at)).into(),
        GraphqlChatExpr::and,
    ));
    // A cached email row changes through either the thread's time or this
    // viewer's history time, and VIEWED_UPDATED sorts on both.
    and_email_tree(
        filters,
        GraphqlEmailExpr::or(
            GraphqlEmailLiteral::UpdatedAt(since(at)).into(),
            GraphqlEmailLiteral::ViewedAt(since(at)).into(),
        ),
    );
    input
}
