//! The operator's routes for teammate runtimes, for internal callers only
//! (the internal API key): `teammates_admin channels` and `teammates_admin
//! runtime` call them, so this service holds the database, the release
//! catalog and the bucket, and the operator needs neither database nor AWS
//! access.
//!
//! Release channels ([`release_channels_router`]):
//!
//! - `GET /internal/release-channels`: every channel.
//! - `POST /internal/release-channels`: create one.
//! - `GET /internal/release-channels/{channel}`: one channel.
//! - `PUT /internal/release-channels/{channel}/settings`: replace its
//!   settings, only while they are still the ones the caller read.
//! - `PUT /internal/release-channels/{channel}/candidate`: roll a released
//!   version in batches.
//! - `PUT /internal/release-channels/{channel}/target`: make a released
//!   version the target at once.
//! - `POST /internal/release-channels/{channel}/promote`: make the
//!   candidate the target now.
//! - `POST /internal/release-channels/{channel}/pause` and `/resume`.
//! - `PUT /internal/release-channels/computers/{computer}`: pin a computer
//!   to a channel, or return it to the default.
//!
//! Runtime updates ([`runtime_updates_router`]), only where this service
//! runs the computer operator:
//!
//! - `POST /internal/runtime-updates`: request one computer's update.
//! - `GET /internal/runtime-updates/{id}`: its outcome.
//!
//! Answers carry ids, versions, settings, times and counts; the bundle's
//! presigned URL is never logged or echoed.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use chrono::{DateTime, Utc};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    InternalOnly, MacroAuthorizationExtractor, MacroAuthorizationState, require_internal,
};
use model_error_response::ErrorResponse;
use semver::Version;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use hosted_runtimes_core::channel_admin::{ChannelAdmin, ChannelAdminError};
use hosted_runtimes_core::ids::ComputerId;
use hosted_runtimes_core::ports::{ReleaseChannels, RuntimeReleaseCatalog};
use hosted_runtimes_core::release_channel::{
    BatchPlan, ChannelName, ChannelSettings, NewReleaseChannel, PauseReason, PromoteRefusal,
    ReleaseChannel, ReleaseChannelError, RuntimeMajor,
};
use hosted_runtimes_core::runtime_update::{
    RuntimeBundle, RuntimeRefusal, RuntimeUpdateAdmin, RuntimeUpdateOutcome, RuntimeUpdateRequested,
};
use hosted_runtimes_core::service::{Clock, ComputerError};

#[cfg(test)]
mod test;

/// Router state for the release channel routes.
pub struct ReleaseChannelsRouterState<Channels, Catalog, Time, Auth> {
    /// The operator's channel commands.
    pub admin: Arc<ChannelAdmin<Channels, Catalog, Time>>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<Channels, Catalog, Time, Auth> Clone
    for ReleaseChannelsRouterState<Channels, Catalog, Time, Auth>
{
    fn clone(&self) -> Self {
        Self {
            admin: Arc::clone(&self.admin),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Channels, Catalog, Time, Auth>
    FromRef<ReleaseChannelsRouterState<Channels, Catalog, Time, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &ReleaseChannelsRouterState<Channels, Catalog, Time, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Router state for the runtime update routes.
pub struct RuntimeUpdatesRouterState<Updates, Auth> {
    /// The operator's runtime update commands.
    pub updates: Arc<Updates>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<Updates, Auth> Clone for RuntimeUpdatesRouterState<Updates, Auth> {
    fn clone(&self) -> Self {
        Self {
            updates: Arc::clone(&self.updates),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Updates, Auth> FromRef<RuntimeUpdatesRouterState<Updates, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &RuntimeUpdatesRouterState<Updates, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The operator's release channel routes, for internal callers only.
pub fn release_channels_router<Channels, Catalog, Time, Auth>(
    state: ReleaseChannelsRouterState<Channels, Catalog, Time, Auth>,
) -> Router
where
    Channels: ReleaseChannels + 'static,
    Catalog: RuntimeReleaseCatalog + 'static,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let authorization = state.authorization_state.clone();
    Router::new().nest(
        "/internal/release-channels",
        Router::new()
            .route(
                "/",
                get(list::<Channels, Catalog, Time, Auth>)
                    .post(create::<Channels, Catalog, Time, Auth>),
            )
            .route(
                "/computers/{computer}",
                put(pin::<Channels, Catalog, Time, Auth>),
            )
            .route("/{channel}", get(show::<Channels, Catalog, Time, Auth>))
            .route(
                "/{channel}/settings",
                put(edit::<Channels, Catalog, Time, Auth>),
            )
            .route(
                "/{channel}/candidate",
                put(set_candidate::<Channels, Catalog, Time, Auth>),
            )
            .route(
                "/{channel}/target",
                put(set_target::<Channels, Catalog, Time, Auth>),
            )
            .route(
                "/{channel}/promote",
                post(promote::<Channels, Catalog, Time, Auth>),
            )
            .route(
                "/{channel}/pause",
                post(pause::<Channels, Catalog, Time, Auth>),
            )
            .route(
                "/{channel}/resume",
                post(resume::<Channels, Catalog, Time, Auth>),
            )
            .with_state(state)
            .layer(require_internal(authorization)),
    )
}

/// The operator's runtime update routes, for internal callers only.
pub fn runtime_updates_router<Updates, Auth>(
    state: RuntimeUpdatesRouterState<Updates, Auth>,
) -> Router
where
    Updates: RuntimeUpdateAdmin + 'static,
    Auth: MacroAuthorizationService,
{
    let authorization = state.authorization_state.clone();
    Router::new().nest(
        "/internal/runtime-updates",
        Router::new()
            .route("/", post(request_update::<Updates, Auth>))
            .route("/{id}", get(update_outcome::<Updates, Auth>))
            .with_state(state)
            .layer(require_internal(authorization)),
    )
}

/// How a channel rolls out, as the operator sets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsView {
    /// Cumulative percents of the channel's computers per batch, ending at
    /// 100.
    pub batches: Vec<u8>,
    /// Whether a rollback pauses the channel.
    pub pause_on_rollback: bool,
    /// Whether computers with no channel of their own follow this one.
    pub is_default: bool,
    /// Whether the channel rolls each newer release of its major as it is
    /// released. Off when a request leaves it out.
    #[serde(default)]
    pub follow_newest: bool,
}

impl SettingsView {
    fn of(settings: &ChannelSettings) -> Self {
        Self {
            batches: settings.batches.percents().to_vec(),
            pause_on_rollback: settings.pause_on_rollback,
            is_default: settings.is_default,
            follow_newest: settings.follow_newest,
        }
    }

    /// These settings over `stored`'s: the ones this view does not show
    /// stay as stored.
    fn over(&self, stored: &ChannelSettings) -> Result<ChannelSettings, OperatorHttpError> {
        Ok(ChannelSettings {
            batches: BatchPlan::try_new(self.batches.clone()).map_err(bad_request)?,
            pause_on_rollback: self.pause_on_rollback,
            is_default: self.is_default,
            follow_newest: self.follow_newest,
            ..stored.clone()
        })
    }
}

/// A channel's pause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PauseView {
    /// When it was paused.
    pub at: DateTime<Utc>,
    /// Why, as the operator or the rollout said.
    pub reason: String,
}

/// A release channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelView {
    /// Its name.
    pub name: String,
    /// The runtime major it tracks.
    pub major: u16,
    /// The release its computers should run.
    pub target: Option<String>,
    /// The release rolling out to become the target.
    pub candidate: Option<String>,
    /// How it rolls out.
    pub settings: SettingsView,
    /// Set while it is paused.
    pub pause: Option<PauseView>,
    /// When it was last resumed.
    pub resumed_at: Option<DateTime<Utc>>,
    /// When the target was last set.
    pub set_at: DateTime<Utc>,
    /// When anything about it last changed.
    pub updated_at: DateTime<Utc>,
}

impl From<ReleaseChannel> for ChannelView {
    fn from(channel: ReleaseChannel) -> Self {
        Self {
            name: channel.name.as_str().to_owned(),
            major: channel.major.get(),
            target: channel.target.as_ref().map(ToString::to_string),
            candidate: channel.candidate.as_ref().map(ToString::to_string),
            settings: SettingsView::of(&channel.settings),
            pause: channel.pause.map(|pause| PauseView {
                at: pause.at,
                reason: pause.reason.as_str().to_owned(),
            }),
            resumed_at: channel.resumed_at,
            set_at: channel.set_at,
            updated_at: channel.updated_at,
        }
    }
}

/// A new channel.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateRequest {
    /// Its name.
    pub name: String,
    /// The runtime major it tracks.
    pub major: u64,
    /// How it rolls out.
    pub settings: SettingsView,
}

/// New settings for a channel, from the ones the caller read.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditRequest {
    /// The settings the caller was shown.
    pub read: SettingsView,
    /// The settings to write.
    pub settings: SettingsView,
}

/// A release to roll, make the target, or promote.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VersionRequest {
    /// The release's SemVer version.
    pub version: String,
}

/// Why a channel is paused.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PauseRequest {
    /// The operator's reason.
    pub reason: String,
}

/// Whether a pause, resume or promotion changed the channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedView {
    /// False when there was nothing to do.
    pub changed: bool,
}

/// The channel a computer is pinned to; `None` for the default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PinRequest {
    /// The channel, or `None` to return it to the default.
    pub channel: Option<String>,
}

/// The channel a computer had before a pin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinView {
    /// Its channel before; `None` for the default.
    pub previous: Option<String>,
}

/// One computer's runtime update. No `Debug`: the bundle's URL is
/// presigned.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateRequest {
    /// The computer.
    pub computer: ComputerId,
    /// The bundle: its version, digest and presigned download URL.
    pub bundle: RuntimeBundle,
}

/// A recorded runtime update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    /// The request's id.
    pub id: Uuid,
}

/// A runtime update's outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutcomeView {
    /// `None` while it is pending.
    pub outcome: Option<RuntimeUpdateOutcome>,
    /// Why the guest refused it, when it did.
    pub refusal: Option<RuntimeRefusal>,
}

/// A refused or failed request.
pub enum OperatorHttpError {
    /// The request itself is wrong (400).
    BadRequest(String),
    /// No such channel or computer (404).
    NotFound(String),
    /// It conflicts with what is stored (409).
    Conflict(String),
    /// The version is not a release the channel can take, or the bundle is
    /// not one the computer would take (422).
    Unprocessable(String),
    /// The release catalog could not be read (502).
    Upstream,
    /// Storage failed (500).
    Internal,
}

fn bad_request(error: impl std::fmt::Display) -> OperatorHttpError {
    OperatorHttpError::BadRequest(error.to_string())
}

impl IntoResponse for OperatorHttpError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            Self::NotFound(message) => (StatusCode::NOT_FOUND, message),
            Self::Conflict(message) => (StatusCode::CONFLICT, message),
            Self::Unprocessable(message) => (StatusCode::UNPROCESSABLE_ENTITY, message),
            Self::Upstream => (
                StatusCode::BAD_GATEWAY,
                "the release catalog could not be read".to_owned(),
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage failed".to_owned(),
            ),
        };
        (
            status,
            Json(ErrorResponse {
                message: message.into(),
            }),
        )
            .into_response()
    }
}

impl<Err: std::error::Error + Send + Sync + 'static> From<ChannelAdminError<Err>>
    for OperatorHttpError
{
    fn from(error: ChannelAdminError<Err>) -> Self {
        match error {
            ChannelAdminError::Channel(error) => match error {
                ReleaseChannelError::NotFound(_) | ReleaseChannelError::UnknownComputer(_) => {
                    Self::NotFound(error.to_string())
                }
                ReleaseChannelError::Exists(_)
                | ReleaseChannelError::DefaultTaken
                | ReleaseChannelError::Changed(_) => Self::Conflict(error.to_string()),
                ReleaseChannelError::WrongMajor { .. } | ReleaseChannelError::BuildMetadata(_) => {
                    Self::Unprocessable(error.to_string())
                }
                ReleaseChannelError::Storage(error) => {
                    tracing::error!(error = ?error, "release channel storage failed");
                    Self::Internal
                }
            },
            ChannelAdminError::Refused(PromoteRefusal::Catalog(error)) => {
                tracing::error!(error = ?error, "release catalog could not be read");
                Self::Upstream
            }
            ChannelAdminError::Refused(refusal) => Self::Unprocessable(refusal.to_string()),
        }
    }
}

impl From<ComputerError> for OperatorHttpError {
    fn from(error: ComputerError) -> Self {
        tracing::error!(error = ?error, "runtime update request failed");
        Self::Internal
    }
}

fn channel_name(name: String) -> Result<ChannelName, OperatorHttpError> {
    ChannelName::try_new(name).map_err(bad_request)
}

fn version(text: &str) -> Result<Version, OperatorHttpError> {
    Version::parse(text).map_err(bad_request)
}

type ChannelsState<Channels, Catalog, Time, Auth> =
    State<ReleaseChannelsRouterState<Channels, Catalog, Time, Auth>>;
type Internal<Auth> = MacroAuthorizationExtractor<Auth, InternalOnly>;

#[tracing::instrument(name = "release_channels.list_request", skip_all)]
async fn list<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
) -> Result<Json<Vec<ChannelView>>, OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let channels = state.admin.list().await?;
    Ok(Json(channels.into_iter().map(ChannelView::from).collect()))
}

#[tracing::instrument(name = "release_channels.show_request", skip_all, fields(channel = %channel))]
async fn show<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
    Path(channel): Path<String>,
) -> Result<Json<ChannelView>, OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let channel = state.admin.get(&channel_name(channel)?).await?;
    Ok(Json(channel.into()))
}

#[tracing::instrument(name = "release_channels.create_request", skip_all, fields(channel = %request.name))]
async fn create<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
    Json(request): Json<CreateRequest>,
) -> Result<(StatusCode, Json<ChannelView>), OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let channel = NewReleaseChannel {
        name: channel_name(request.name)?,
        major: RuntimeMajor::try_new(request.major).map_err(bad_request)?,
        settings: request.settings.over(&ChannelSettings::default())?,
    };
    let created = state.admin.create(channel).await?;
    Ok((StatusCode::CREATED, Json(created.into())))
}

#[tracing::instrument(name = "release_channels.edit_request", skip_all, fields(channel = %channel))]
async fn edit<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
    Path(channel): Path<String>,
    Json(request): Json<EditRequest>,
) -> Result<Json<ChannelView>, OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let name = channel_name(channel)?;
    let stored = state.admin.get(&name).await?.settings;
    // What the caller read must still be what is stored, and the write is
    // conditional on that too, so an edit made from an older view is refused.
    if SettingsView::of(&stored) != request.read {
        return Err(OperatorHttpError::Conflict(format!(
            "release channel {name} changed since it was read: read it again and retry"
        )));
    }
    let settings = request.settings.over(&stored)?;
    let edited = state.admin.edit(&name, &stored, &settings).await?;
    Ok(Json(edited.into()))
}

#[tracing::instrument(name = "release_channels.candidate_request", skip_all, fields(channel = %channel, version = %request.version))]
async fn set_candidate<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
    Path(channel): Path<String>,
    Json(request): Json<VersionRequest>,
) -> Result<Json<ChannelView>, OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let channel = state
        .admin
        .set_candidate(&channel_name(channel)?, &version(&request.version)?)
        .await?;
    Ok(Json(channel.into()))
}

#[tracing::instrument(name = "release_channels.target_request", skip_all, fields(channel = %channel, version = %request.version))]
async fn set_target<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
    Path(channel): Path<String>,
    Json(request): Json<VersionRequest>,
) -> Result<Json<ChannelView>, OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let channel = state
        .admin
        .set_target(&channel_name(channel)?, &version(&request.version)?)
        .await?;
    Ok(Json(channel.into()))
}

#[tracing::instrument(name = "release_channels.promote_request", skip_all, fields(channel = %channel, version = %request.version))]
async fn promote<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
    Path(channel): Path<String>,
    Json(request): Json<VersionRequest>,
) -> Result<Json<ChangedView>, OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let changed = state
        .admin
        .promote(&channel_name(channel)?, &version(&request.version)?)
        .await?;
    Ok(Json(ChangedView { changed }))
}

#[tracing::instrument(name = "release_channels.pause_request", skip_all, fields(channel = %channel))]
async fn pause<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
    Path(channel): Path<String>,
    Json(request): Json<PauseRequest>,
) -> Result<Json<ChangedView>, OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let reason = PauseReason::try_new(request.reason).map_err(bad_request)?;
    let changed = state.admin.pause(&channel_name(channel)?, &reason).await?;
    Ok(Json(ChangedView { changed }))
}

#[tracing::instrument(name = "release_channels.resume_request", skip_all, fields(channel = %channel))]
async fn resume<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
    Path(channel): Path<String>,
) -> Result<Json<ChangedView>, OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let changed = state.admin.resume(&channel_name(channel)?).await?;
    Ok(Json(ChangedView { changed }))
}

#[tracing::instrument(name = "release_channels.pin_request", skip_all, fields(computer_id = %computer))]
async fn pin<Channels, Catalog, Time, Auth>(
    State(state): ChannelsState<Channels, Catalog, Time, Auth>,
    _internal: Internal<Auth>,
    Path(computer): Path<ComputerId>,
    Json(request): Json<PinRequest>,
) -> Result<Json<PinView>, OperatorHttpError>
where
    Channels: ReleaseChannels,
    Catalog: RuntimeReleaseCatalog,
    Time: Clock,
    Auth: MacroAuthorizationService,
{
    let channel = request.channel.map(channel_name).transpose()?;
    let previous = state.admin.pin(computer, channel.as_ref()).await?;
    Ok(Json(PinView {
        previous: previous.map(|name| name.as_str().to_owned()),
    }))
}

#[tracing::instrument(name = "runtime_updates.request", skip_all, fields(computer_id = %request.computer, version = %request.bundle.version))]
async fn request_update<Updates, Auth>(
    State(state): State<RuntimeUpdatesRouterState<Updates, Auth>>,
    _internal: Internal<Auth>,
    Json(request): Json<UpdateRequest>,
) -> Result<(StatusCode, Json<UpdateView>), OperatorHttpError>
where
    Updates: RuntimeUpdateAdmin,
    Auth: MacroAuthorizationService,
{
    if !request.bundle.well_formed() {
        return Err(OperatorHttpError::BadRequest(
            "the bundle is not a version, a SHA-256 digest and an https URL".to_owned(),
        ));
    }
    match state
        .updates
        .request(request.computer, &request.bundle)
        .await?
    {
        RuntimeUpdateRequested::Recorded(id) => Ok((StatusCode::CREATED, Json(UpdateView { id }))),
        RuntimeUpdateRequested::NotFromBucket => Err(OperatorHttpError::Unprocessable(
            "the bundle is not from this deployment's runtime bucket".to_owned(),
        )),
        RuntimeUpdateRequested::Ineligible => Err(OperatorHttpError::Conflict(
            "the computer is not a running agent teammate's on a host this service drives, \
             or another update, move or image upgrade holds it"
                .to_owned(),
        )),
    }
}

#[tracing::instrument(name = "runtime_updates.outcome_request", skip_all, fields(update_id = %id))]
async fn update_outcome<Updates, Auth>(
    State(state): State<RuntimeUpdatesRouterState<Updates, Auth>>,
    _internal: Internal<Auth>,
    Path(id): Path<Uuid>,
) -> Result<Json<OutcomeView>, OperatorHttpError>
where
    Updates: RuntimeUpdateAdmin,
    Auth: MacroAuthorizationService,
{
    let result = state.updates.outcome(id).await?;
    Ok(Json(OutcomeView {
        outcome: result.map(|result| result.outcome),
        refusal: result.and_then(|result| result.refusal),
    }))
}
