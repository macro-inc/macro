//! Attio REST v2 reads through the user's connected Attio app (Pipedream's
//! `attio` app, whose Connect proxy forwards to `https://api.attio.com`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, SecondsFormat, Utc};
use http::{Method, StatusCode};
use integrations_core::served::Actor;
use integrations_core::service::ApiConnectionsService;
use macro_user_id::user_id::MacroUserIdStr;
use serde::de::DeserializeOwned;
use tracing::Instrument;
use uuid::Uuid;
use {import_tracker_core::model::ForbiddenReason, import_tracker_core::model::TrackerError};
use {
    import_tracker_outbound::connection::Connections, import_tracker_outbound::connection::Session,
    import_tracker_outbound::connection::import_job,
};

use import_attio_core::{
    AttioCode, AttioConnections, AttioError, Company, ConnectionCheck, CustomAttributes, Deal,
    Inventory, Member, Object, Person, Read as WorkspaceRead, ReadProgress, RecordId, Scope, Stage,
    Workspace,
};

mod wire;
use wire::{List, WireAttribute, WireMember, WireObject, WireRecord, WireSelf, WireStatus};

#[cfg(test)]
mod test;

/// Attio's catalog app.
const ATTIO_APP: &str = "attio";
/// Attio's API host. Only this host is ever called.
const API: &str = "https://api.attio.com";
/// Records asked for per records query: the endpoint's documented default
/// ("Defaults to 500"). Attio documents no larger maximum.
const RECORD_PAGE: u32 = 500;
/// The most records created at one moment a read takes in one exact-moment
/// query. A moment holding this many fails the read rather than guess.
pub const MOMENT_LIMIT: u32 = 2_000;
/// Attribute definitions asked for per page. List attributes documents
/// `limit`/`offset` but no default, so the read pages explicitly.
const ATTRIBUTE_PAGE: u32 = 100;
/// The system attribute every record has (a timestamp), which records are
/// sorted and filtered by to page stably.
const CREATED_AT: &str = "created_at";
/// The deals attribute whose statuses are the pipeline's stages
/// (<https://docs.attio.com/docs/standard-objects/standard-objects-deals>).
const STAGE_ATTRIBUTE: &str = "stage";
/// Spacing between requests on one user's connection: 10 a second, well
/// inside Attio's 100 reads a second per workspace
/// (<https://docs.attio.com/rest-api/guides/rate-limiting>), leaving room for
/// the score-based limit on records queries and the user's other Attio apps.
const INTERVAL: Duration = Duration::from_millis(100);

/// Which records a records query asks for, by `created_at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordBound {
    /// The oldest page.
    First,
    /// The next page after every record created up to this moment.
    After(DateTime<Utc>),
    /// Every record created at exactly this moment, at most
    /// [`MOMENT_LIMIT`].
    At(DateTime<Utc>),
}

/// Every request an import may issue. Methods, paths and bodies are fixed
/// here; callers supply only a page offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttioRead {
    /// `GET /v2/self`: the token's workspace.
    Identify,
    /// `GET /v2/objects`: the workspace's objects.
    Objects,
    /// `GET /v2/workspace_members`.
    WorkspaceMembers,
    /// `GET /v2/objects/{object}/attributes`, one page.
    Attributes {
        /// The object.
        object: Object,
        /// Attributes skipped.
        offset: u32,
    },
    /// `GET /v2/objects/deals/attributes/stage/statuses`, archived included
    /// so deals still in an archived stage resolve.
    DealStages,
    /// `POST /v2/objects/{object}/records/query`, oldest first.
    Records {
        /// The object.
        object: Object,
        /// Which records, by when they were created.
        bound: RecordBound,
    },
}

impl AttioRead {
    /// The request's method: the records query is a POST, every other read
    /// a GET.
    pub fn method(&self) -> Method {
        match self {
            Self::Records { .. } => Method::POST,
            _ => Method::GET,
        }
    }

    /// The scopes Attio checks for this read, as its reference page names
    /// them. Identify needs none.
    pub fn scopes(&self) -> &'static [Scope] {
        match self {
            Self::Identify => &[],
            Self::Objects | Self::Attributes { .. } | Self::DealStages => {
                &[Scope::ObjectConfiguration]
            }
            Self::WorkspaceMembers => &[Scope::UserManagement],
            Self::Records { .. } => &[Scope::RecordPermission, Scope::ObjectConfiguration],
        }
    }

    /// What the read is, for errors and spans.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Identify => "self",
            Self::Objects => "objects",
            Self::WorkspaceMembers => "workspace members",
            Self::Attributes { .. } => "attributes",
            Self::DealStages => "deal stages",
            Self::Records { .. } => "records",
        }
    }

    /// The request URL.
    pub fn url(&self) -> Result<String, AttioError> {
        let invalid = |_| AttioError::Decode("invalid Attio URL".into());
        let mut url = url::Url::parse(API).map_err(invalid)?;
        match self {
            Self::Identify => url.set_path("/v2/self"),
            Self::Objects => url.set_path("/v2/objects"),
            Self::WorkspaceMembers => url.set_path("/v2/workspace_members"),
            Self::Attributes { object, offset } => {
                url.set_path(&format!("/v2/objects/{}/attributes", object.slug()));
                // Archived attributes are listed too, so archiving one
                // mid-read cannot shift the next page; they are skipped.
                url.query_pairs_mut()
                    .append_pair("show_archived", "true")
                    .append_pair("limit", &ATTRIBUTE_PAGE.to_string())
                    .append_pair("offset", &offset.to_string());
            }
            Self::DealStages => {
                url.set_path(&format!(
                    "/v2/objects/{}/attributes/{STAGE_ATTRIBUTE}/statuses",
                    Object::Deals.slug()
                ));
                url.query_pairs_mut().append_pair("show_archived", "true");
            }
            Self::Records { object, .. } => {
                url.set_path(&format!("/v2/objects/{}/records/query", object.slug()));
            }
        }
        Ok(url.into())
    }

    /// The JSON body: only the records query has one. It sorts by
    /// `created_at`, oldest first, and filters by it with the timestamp
    /// operators Attio documents (`$gt`, `$eq`;
    /// <https://docs.attio.com/rest-api/guides/filtering-and-sorting>,
    /// <https://docs.attio.com/rest-api/attribute-types/attribute-types-timestamp>).
    pub fn body(&self) -> Option<serde_json::Value> {
        let Self::Records { bound, .. } = self else {
            return None;
        };
        let at = |moment: &DateTime<Utc>| moment.to_rfc3339_opts(SecondsFormat::Nanos, true);
        let (limit, filter) = match bound {
            RecordBound::First => (RECORD_PAGE, None),
            RecordBound::After(moment) => (
                RECORD_PAGE,
                Some(serde_json::json!({ CREATED_AT: { "$gt": at(moment) } })),
            ),
            RecordBound::At(moment) => (
                MOMENT_LIMIT,
                Some(serde_json::json!({ CREATED_AT: { "$eq": at(moment) } })),
            ),
        };
        let mut body = serde_json::json!({
            "limit": limit,
            "sorts": [{ "direction": "asc", "attribute": CREATED_AT }],
        });
        if let Some(filter) = filter {
            body["filter"] = filter;
        }
        Some(body)
    }
}

/// Map the shared transport's failure for one read, keeping no provider text.
///
/// Attio answers 401 for a token it no longer accepts. Its 403 (`auth_error`)
/// codes say nothing about scopes, so a refusal is `MissingScope` only when the
/// token's granted scopes (from identify) lack one the read needs, and
/// `Forbidden` otherwise. A 429 that outlasts the retries is `RateLimited`; a
/// server error that does is an `Outage`.
fn map_error(read: AttioRead, error: TrackerError, granted: Option<&Granted>) -> AttioError {
    match error {
        TrackerError::NotConnected => AttioError::NotConnected,
        TrackerError::Forbidden { status: 401, .. } => AttioError::NeedsReauth,
        // A plan refusal says why itself; the scope inference never replaces
        // it.
        TrackerError::Forbidden {
            reason: ForbiddenReason::Billing,
            ..
        } => AttioError::Forbidden {
            code: Some(AttioCode::BillingError),
        },
        TrackerError::Forbidden { .. } => {
            let missing = granted.and_then(|granted| {
                read.scopes()
                    .iter()
                    .copied()
                    .find(|scope| !grants(granted, *scope))
            });
            match missing {
                Some(scope) => AttioError::MissingScope(scope),
                None => AttioError::Forbidden { code: None },
            }
        }
        TrackerError::Upstream { status, .. }
            if status == StatusCode::TOO_MANY_REQUESTS.as_u16() =>
        {
            AttioError::RateLimited
        }
        TrackerError::Upstream { status, .. } if status >= 500 => AttioError::Outage { status },
        // The shared transport keeps no provider text past a refusal, so
        // only a 403's code (above) is known.
        // Google's refused-value answer; Attio never gives it.
        TrackerError::Upstream { status, .. } | TrackerError::InvalidValue { status, .. } => {
            AttioError::Upstream { status, code: None }
        }
        TrackerError::Decode(_) => {
            AttioError::Decode(format!("Attio's {} answer is not JSON", read.name()))
        }
        TrackerError::Transport(_) => AttioError::Transport,
    }
}

/// Why Attio refused a read, from its error answer's documented `code`: only
/// `billing_error` says more than a refusal (Attio's 403 codes say nothing
/// about scopes). Nothing of the body is kept.
fn attio_refusal(body: &str) -> ForbiddenReason {
    match attio_code(body) {
        Some(AttioCode::BillingError) => ForbiddenReason::Billing,
        _ => ForbiddenReason::Other,
    }
}

/// The documented `code` of an Attio error answer, if it has one.
fn attio_code(body: &str) -> Option<AttioCode> {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()?
        .get("code")?
        .as_str()?
        .parse()
        .ok()
}

/// The scopes the connection's token was granted, as `GET /v2/self` lists
/// them.
type Granted = HashSet<String>;

/// Whether `granted` allows `scope`'s reads: Attio's `<scope>-write` grant
/// (`record_permission:read-write`) allows reading too.
fn grants(granted: &Granted, scope: Scope) -> bool {
    let read = <&str>::from(scope);
    granted.contains(read) || granted.contains(&format!("{read}-write"))
}

/// Opens Attio inventories through users' Attio connections that give API
/// access.
pub struct AttioApi<S>(Connections<S>);

impl<S: ApiConnectionsService> AttioApi<S> {
    /// One request budget per user is shared by concurrent imports.
    pub fn new(service: Arc<S>) -> Self {
        Self::with_interval(service, INTERVAL)
    }

    fn with_interval(service: Arc<S>, interval: Duration) -> Self {
        Self(
            Connections::new(service, ATTIO_APP, interval).with_forbidden_classifier(attio_refusal),
        )
    }
}

#[async_trait]
impl<S: ApiConnectionsService> AttioConnections for AttioApi<S> {
    #[tracing::instrument(name = "import.attio.connected", skip_all, err)]
    async fn connected(&self, user: &MacroUserIdStr<'static>) -> Result<bool, AttioError> {
        match self.0.open(user, Actor::User).await {
            Ok(session) if !session.can_revalidate() => Err(AttioError::UnverifiableConnection),
            Ok(_) => Ok(true),
            Err(TrackerError::NotConnected) => Ok(false),
            Err(error) => Err(map_error(AttioRead::Identify, error, None)),
        }
    }

    #[tracing::instrument(
        name = "import.attio.inventory",
        skip_all,
        fields(
            workspace_id = tracing::field::Empty,
            deals_active = tracing::field::Empty,
            companies = tracing::field::Empty,
            people = tracing::field::Empty,
            deals = tracing::field::Empty,
            members = tracing::field::Empty,
            stages = tracing::field::Empty,
            warnings = tracing::field::Empty,
        ),
        err
    )]
    async fn read(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<WorkspaceRead, AttioError> {
        let session = self
            .0
            .open(user, import_job(job))
            .await
            .map_err(|error| map_error(AttioRead::Identify, error, None))?;
        // A connection that names no credential could never be checked
        // against an account switch: refuse before reading anything.
        if !session.can_revalidate() {
            return Err(AttioError::UnverifiableConnection);
        }
        let mut read = Read {
            session,
            granted: None,
            warnings: Vec::new(),
        };
        let span = tracing::Span::current();

        let identify: WireSelf = read.request(AttioRead::Identify).await?;
        read.granted = identify.granted();
        let workspace: Workspace = identify.workspace()?;
        span.record("workspace_id", tracing::field::display(workspace.id));

        let objects: List<WireObject> = read.request(AttioRead::Objects).await?;
        let mut deals_active = lists_deals(&objects);
        let object_ids: HashMap<String, Uuid> = objects
            .data
            .iter()
            .filter_map(|object| Some((object.api_slug.clone()?, object.id.object_id)))
            .collect();
        let envelope = |object: Object| -> Result<Envelope, AttioError> {
            let object_id = object_ids.get(object.slug()).copied().ok_or_else(|| {
                AttioError::Decode(format!("Attio's objects answer lists no {}", object.slug()))
            })?;
            Ok(Envelope {
                workspace_id: workspace.id,
                object_id,
            })
        };

        let members: List<WireMember> = read.request(AttioRead::WorkspaceMembers).await?;
        let members: Vec<Member> = members.data.into_iter().map(Member::from).collect();

        let mut stages = Vec::new();
        if deals_active {
            match read.stages().await? {
                Some(found) => stages = found,
                // Only a fresh listing without deals shows they were turned
                // off; otherwise the stages are missing and the deals cannot
                // be planned with them.
                None => {
                    let objects: List<WireObject> = read.request(AttioRead::Objects).await?;
                    if lists_deals(&objects) {
                        return Err(AttioError::DealStagesNotFound);
                    }
                    deals_active = false;
                }
            }
        }
        if !deals_active {
            read.warnings.push(
                "Attio deals are not turned on in this workspace, so no deals or deal stages are read."
                    .into(),
            );
        }
        span.record("deals_active", deals_active);

        let objects: &[Object] = match deals_active {
            true => &[Object::Companies, Object::People, Object::Deals],
            false => &[Object::Companies, Object::People],
        };
        let mut custom_attributes = Vec::new();
        for object in objects {
            custom_attributes.extend(read.custom_attributes(*object).await?);
        }

        let mut counts = ReadProgress::default();
        let companies: Vec<Company> = read
            .records(Object::Companies, envelope(Object::Companies)?, |count| {
                counts.companies = count;
                progress(counts);
            })
            .await?
            .into_iter()
            .map(|record| wire::company(record, &mut read.warnings))
            .collect();
        let people: Vec<Person> = read
            .records(Object::People, envelope(Object::People)?, |count| {
                counts.people = count;
                progress(counts);
            })
            .await?
            .into_iter()
            .map(|record| wire::person(record, &mut read.warnings))
            .collect();
        let deals: Vec<Deal> = match deals_active {
            true => read
                .records(Object::Deals, envelope(Object::Deals)?, |count| {
                    counts.deals = count;
                    progress(counts);
                })
                .await?
                .into_iter()
                .map(|record| wire::deal(record, &mut read.warnings))
                .collect(),
            false => Vec::new(),
        };

        // The read took a while: what it read is handed on only if the user
        // still reads Attio through the same account.
        let current = self
            .0
            .open(user, import_job(job))
            .await
            .map_err(|error| map_error(AttioRead::Identify, error, None))?;
        if !read.session.uses_same_credential(&current) {
            return Err(AttioError::ConnectionChanged);
        }

        span.record("companies", companies.len());
        span.record("people", people.len());
        span.record("deals", deals.len());
        span.record("members", members.len());
        span.record("stages", stages.len());
        span.record("warnings", read.warnings.len());
        Ok(WorkspaceRead {
            inventory: Inventory {
                workspace,
                members,
                stages,
                companies,
                people,
                deals,
                custom_attributes,
                warnings: read.warnings,
            },
            connection: Box::new(StillReading(read.session)),
        })
    }
}

/// The workspace and object a records query's answers must belong to.
#[derive(Debug, Clone, Copy)]
struct Envelope {
    workspace_id: Uuid,
    object_id: Uuid,
}

/// Whether an object listing includes deals.
fn lists_deals(objects: &List<WireObject>) -> bool {
    objects
        .data
        .iter()
        .any(|object| object.api_slug.as_deref() == Some(Object::Deals.slug()))
}

/// The check that a read's connection still stands, holding its session.
struct StillReading<S>(Session<S>);

#[async_trait]
impl<S: ApiConnectionsService> ConnectionCheck for StillReading<S> {
    #[tracing::instrument(name = "import.attio.connection_check", skip_all, err)]
    async fn still_current(&self) -> Result<(), AttioError> {
        match self.0.still_current().await {
            Ok(true) => Ok(()),
            Ok(false) => Err(AttioError::ConnectionChanged),
            Err(error) => Err(map_error(AttioRead::Identify, error, None)),
        }
    }
}

/// One inventory read through one connection.
struct Read<S> {
    session: Session<S>,
    /// The token's scopes, once identify has answered.
    granted: Option<Granted>,
    /// Ids and fixed words only, never names, emails or domains.
    warnings: Vec<String>,
}

impl<S: ApiConnectionsService> Read<S> {
    /// Send one read through the shared paced, retried transport (429s wait
    /// for `Retry-After`) and decode its answer.
    async fn request<T: DeserializeOwned>(&self, read: AttioRead) -> Result<T, AttioError> {
        let value = self
            .session
            .read(read.method(), &read.url()?, read.body().as_ref())
            .instrument(tracing::info_span!(
                "import.attio.request",
                read = read.name()
            ))
            .await
            .map_err(|error| map_error(read, error, self.granted.as_ref()))?;
        wire::decode(read.name(), value)
    }

    /// The deals `stage` statuses in Attio's order, or `None` when Attio
    /// answers that deals or their stage attribute are not found (404). That
    /// alone does not say deals are off: a missing attribute and a proxy
    /// answer 404 too.
    async fn stages(&self) -> Result<Option<Vec<Stage>>, AttioError> {
        match self
            .request::<List<WireStatus>>(AttioRead::DealStages)
            .await
        {
            Ok(statuses) => Ok(Some(statuses.data.into_iter().map(Stage::from).collect())),
            Err(AttioError::Upstream { status: 404, .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// An object's workspace-added attribute slugs, sorted.
    async fn custom_attributes(
        &self,
        object: Object,
    ) -> Result<Option<CustomAttributes>, AttioError> {
        let mut slugs = Vec::new();
        let mut seen = HashSet::new();
        let mut offset = 0;
        loop {
            let page: List<WireAttribute> = self
                .request(AttioRead::Attributes { object, offset })
                .await?;
            let received = page.data.len();
            for attribute in page.data {
                // System attributes count too, so a repeated page of them
                // cannot keep the read paging.
                if !seen.insert(attribute.id.attribute_id) {
                    return Err(AttioError::Decode(
                        "Attio's attributes answer repeated an attribute already read".into(),
                    ));
                }
                if !attribute.is_system_attribute && !attribute.is_archived {
                    slugs.push(attribute.api_slug);
                }
            }
            match next_offset(offset, received, ATTRIBUTE_PAGE, "attributes")? {
                Some(next) => offset = next,
                None => break,
            }
        }
        slugs.sort();
        Ok((!slugs.is_empty()).then_some(CustomAttributes { object, slugs }))
    }

    /// Every record of one object, oldest first.
    ///
    /// No offsets: each page asks for records created strictly after the
    /// newest moment already resolved. A full page ends at a moment that may
    /// hold more records than fit, so that moment is then read whole with one
    /// exact-moment query (at most [`MOMENT_LIMIT`]) before the read moves
    /// past it. A record created or deleted mid-read therefore never shifts a
    /// surviving one out: every query is a fresh filter, and a moment is
    /// never split across queries. A page shorter than the limit is the end
    /// (<https://docs.attio.com/rest-api/guides/pagination>).
    async fn records(
        &self,
        object: Object,
        envelope: Envelope,
        mut progress: impl FnMut(usize),
    ) -> Result<Vec<WireRecord>, AttioError> {
        let span = tracing::info_span!(
            "import.attio.records",
            object = object.slug(),
            pages = tracing::field::Empty,
            records = tracing::field::Empty,
        );

        async {
            let mut records = Vec::new();
            let mut seen: HashSet<RecordId> = HashSet::new();
            let mut bound = RecordBound::First;
            let mut pages: u32 = 0;
            let mut take = |page: List<WireRecord>,
                            records: &mut Vec<WireRecord>|
             -> Result<Option<DateTime<Utc>>, AttioError> {
                let mut newest = None;
                for record in page.data {
                    if !record.belongs_to(envelope.workspace_id, envelope.object_id) {
                        return Err(AttioError::Decode(format!(
                            "Attio's records answer for {} holds a record of another workspace or object",
                            object.slug()
                        )));
                    }
                    newest = newest.max(Some(record.created_at()));
                    if seen.insert(record.id()) {
                        records.push(record);
                    }
                }
                Ok(newest)
            };
            loop {
                let page: List<WireRecord> =
                    self.request(AttioRead::Records { object, bound }).await?;
                pages += 1;
                let received = page.data.len();
                if let RecordBound::After(after) = bound
                    && page.data.iter().any(|record| record.created_at() <= after)
                {
                    return Err(AttioError::Decode(format!(
                        "Attio's records answer for {} ignored its created_at filter",
                        object.slug()
                    )));
                }
                let newest = take(page, &mut records)?;
                progress(records.len());
                let (Some(moment), false) = (newest, short(received, RECORD_PAGE, "records")?)
                else {
                    break;
                };

                // The page ended at `moment`; read every record of it at once.
                let whole: List<WireRecord> = self
                    .request(AttioRead::Records {
                        object,
                        bound: RecordBound::At(moment),
                    })
                    .await?;
                pages += 1;
                if whole.data.iter().any(|record| record.created_at() != moment) {
                    return Err(AttioError::Decode(format!(
                        "Attio's records answer for {} ignored its created_at filter",
                        object.slug()
                    )));
                }
                if !short(whole.data.len(), MOMENT_LIMIT, "records")? {
                    return Err(AttioError::TooManyAtOneMoment { object });
                }
                take(whole, &mut records)?;
                progress(records.len());
                bound = RecordBound::After(moment);
            }

            let span = tracing::Span::current();
            span.record("pages", pages);
            span.record("records", records.len());
            Ok(records)
        }
        .instrument(span)
        .await
    }
}

/// Whether a page that answered `received` items for `limit` is the last
/// (shorter than `limit`). A longer page fails the read.
fn short(received: usize, limit: u32, what: &'static str) -> Result<bool, AttioError> {
    let received = u32::try_from(received)
        .map_err(|_| AttioError::Decode(format!("Attio's {what} page is too long")))?;
    if received > limit {
        return Err(AttioError::Decode(format!(
            "Attio's {what} page is longer than asked for"
        )));
    }
    Ok(received < limit)
}

/// The next page's offset after one that answered `received` items, or
/// `None` when it was the last (shorter than `limit`).
fn next_offset(
    offset: u32,
    received: usize,
    limit: u32,
    what: &'static str,
) -> Result<Option<u32>, AttioError> {
    let received = u32::try_from(received)
        .map_err(|_| AttioError::Decode(format!("Attio's {what} page is too long")))?;
    if received > limit {
        return Err(AttioError::Decode(format!(
            "Attio's {what} page is longer than asked for"
        )));
    }
    if received < limit {
        return Ok(None);
    }
    offset
        .checked_add(limit)
        .map(Some)
        .ok_or_else(|| AttioError::Decode(format!("Attio holds too many {what} to page through")))
}
