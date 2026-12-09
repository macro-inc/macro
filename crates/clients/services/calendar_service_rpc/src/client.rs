//! The gRPC client: [`CalendarRpcClient`] implements [`CalendarMutations`] and
//! [`SchedulingAdministration`] over the calendar service's gRPC listener.
//!
//! The channel's mTLS certificate is the caller's identity. Every call carries
//! a deadline, zstd compression, the caller's trace context and an `rpc.client`
//! span (`macro_rpc::client`). Reads and idempotent writes are retried on
//! transport `UNAVAILABLE` without a domain code (which may replay after the
//! service acted); non-idempotent writes (`CreateEvent`, `UpdateEvent` with
//! `macro_call` or conference creation, `InviteGuests`, `CopySharedEvent`,
//! `RespondToJoinRequest`, `ChangeBooking`) are sent once.

use std::time::Duration;

use chrono::{DateTime, NaiveDate, Utc};
use macro_rpc::client::{
    ConnectError, Credentials, Endpoint, Idempotency, Method, TracedChannel, traced, unary,
};
use macro_rpc::convert::required;
use macro_rpc::tls::InternalRpcCredentials;
use tonic::transport::Channel;
use uuid::Uuid;

use crate::api::{
    Booking, BookingChange, BookingInsights, CalendarColor, CalendarEvent, CalendarJoinRequest,
    ConferenceChange, CreateEventParams, DeleteEventParams, InsightQuery, InviteGuestsParams,
    MacroUserIdStr, Profile, RespondToEventParams, Slot, UpdateEventParams, VisibleCalendar,
};
use crate::convert;
use crate::errors::CalendarRpcError;
use crate::generated as proto;
use crate::generated::calendar_mutations_client::CalendarMutationsClient;
use crate::generated::scheduling_administration_client::SchedulingAdministrationClient;
use crate::server::MAX_MESSAGE_BYTES;
use crate::service::{CalendarMutations, SchedulingAdministration};

/// Timeout for calendar mutation RPCs, matching the HTTP client.
const MUTATION_TIMEOUT: Duration = Duration::from_secs(30);
/// Timeout for scheduling administration RPCs, matching the HTTP client.
const SCHEDULING_TIMEOUT: Duration = Duration::from_secs(60);
/// How long a connect and TLS handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

const CALENDAR_MUTATIONS: &str = proto::calendar_mutations_server::SERVICE_NAME;
const SCHEDULING_ADMINISTRATION: &str = proto::scheduling_administration_server::SERVICE_NAME;

/// The calendar service's internal API over gRPC.
#[derive(Clone)]
pub struct CalendarRpcClient {
    mutations: CalendarMutationsClient<TracedChannel>,
    scheduling: SchedulingAdministrationClient<TracedChannel>,
}

impl std::fmt::Debug for CalendarRpcClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CalendarRpcClient")
            .finish_non_exhaustive()
    }
}

/// `$client`, a generated client, with the message limits and the compression
/// both sides use.
macro_rules! configured {
    ($client:expr) => {{
        let mut client = $client
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        for encoding in macro_rpc::COMPRESSION {
            client = client.accept_compressed(encoding);
        }
        client
    }};
}

impl CalendarRpcClient {
    /// A client of the calendar service at `url` (its `CalendarServiceRpcUrl`),
    /// which must present a certificate of the CA naming `server_identity`
    /// (its `CalendarServiceRpcIdentity`), presenting `credentials`. Makes no
    /// request.
    pub fn connect(
        url: &impl std::fmt::Display,
        server_identity: &impl std::fmt::Display,
        credentials: &InternalRpcCredentials,
    ) -> Result<Self, ConnectError> {
        Self::new(&Endpoint {
            url: url.to_string(),
            credentials: Credentials::CaSigned {
                ca_bundle_pem: credentials.ca_bundle_pem.clone(),
                certificate_pem: credentials.certificate_pem.clone(),
                key_pem: credentials.private_key_pem.clone(),
                server_identity: server_identity.to_string(),
            },
            connect_timeout: CONNECT_TIMEOUT,
        })
    }

    /// A client for `endpoint`, whose client certificate identifies this
    /// service. Makes no request: it connects on the first call and reconnects
    /// as needed.
    pub fn new(endpoint: &Endpoint) -> Result<Self, ConnectError> {
        Ok(Self::over_channel(macro_rpc::client::channel(endpoint)?))
    }

    /// A client over an already built `channel` (tests use an in-memory one).
    pub fn over_channel(channel: Channel) -> Self {
        let channel = traced(channel);
        Self {
            mutations: configured!(CalendarMutationsClient::new(channel.clone())),
            scheduling: configured!(SchedulingAdministrationClient::new(channel)),
        }
    }
}

fn method(service: &'static str, method: &'static str) -> Method {
    Method { service, method }
}

impl CalendarMutations for CalendarRpcClient {
    type Error = CalendarRpcError;

    async fn create_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: CreateEventParams,
    ) -> Result<CalendarEvent, CalendarRpcError> {
        let answer = unary(
            method(CALENDAR_MUTATIONS, "CreateEvent"),
            // Creating an event writes to the provider and invites attendees;
            // never retry automatically at the transport layer.
            Idempotency::Once,
            MUTATION_TIMEOUT,
            convert::create_event_request(&acting_user, params),
            |request| {
                let mut client = self.mutations.clone();
                async move { client.create_event(request).await }
            },
        )
        .await?;
        Ok(required(answer.event, "event")?.try_into()?)
    }

    async fn list_visible_calendars(
        &self,
        acting_user: MacroUserIdStr<'static>,
    ) -> Result<Vec<VisibleCalendar>, CalendarRpcError> {
        let answer = unary(
            method(CALENDAR_MUTATIONS, "ListVisibleCalendars"),
            Idempotency::Idempotent,
            MUTATION_TIMEOUT,
            convert::list_visible_calendars_request(&acting_user),
            |request| {
                let mut client = self.mutations.clone();
                async move { client.list_visible_calendars(request).await }
            },
        )
        .await?;
        Ok(answer
            .calendars
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, _>>()?)
    }

    async fn set_calendar_color(
        &self,
        acting_user: MacroUserIdStr<'static>,
        calendar_id: Uuid,
        color: Option<CalendarColor>,
    ) -> Result<(), CalendarRpcError> {
        unary(
            method(CALENDAR_MUTATIONS, "SetCalendarColor"),
            Idempotency::Idempotent,
            MUTATION_TIMEOUT,
            convert::set_calendar_color_request(&acting_user, calendar_id, color),
            |request| {
                let mut client = self.mutations.clone();
                async move { client.set_calendar_color(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn update_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: UpdateEventParams,
    ) -> Result<CalendarEvent, CalendarRpcError> {
        let idempotency = update_event_idempotency(&params);
        let answer = unary(
            method(CALENDAR_MUTATIONS, "UpdateEvent"),
            idempotency,
            MUTATION_TIMEOUT,
            convert::update_event_request(&acting_user, params),
            |request| {
                let mut client = self.mutations.clone();
                async move { client.update_event(request).await }
            },
        )
        .await?;
        Ok(required(answer.event, "event")?.try_into()?)
    }

    async fn delete_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: DeleteEventParams,
    ) -> Result<(), CalendarRpcError> {
        unary(
            method(CALENDAR_MUTATIONS, "DeleteEvent"),
            Idempotency::Idempotent,
            MUTATION_TIMEOUT,
            convert::delete_event_request(&acting_user, params),
            |request| {
                let mut client = self.mutations.clone();
                async move { client.delete_event(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn respond_to_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: RespondToEventParams,
    ) -> Result<CalendarEvent, CalendarRpcError> {
        let answer = unary(
            method(CALENDAR_MUTATIONS, "RespondToEvent"),
            Idempotency::Idempotent,
            MUTATION_TIMEOUT,
            convert::respond_to_event_request(&acting_user, params),
            |request| {
                let mut client = self.mutations.clone();
                async move { client.respond_to_event(request).await }
            },
        )
        .await?;
        Ok(required(answer.event, "event")?.try_into()?)
    }

    async fn invite_guests(
        &self,
        acting_user: MacroUserIdStr<'static>,
        params: InviteGuestsParams,
    ) -> Result<CalendarEvent, CalendarRpcError> {
        let answer = unary(
            method(CALENDAR_MUTATIONS, "InviteGuests"),
            // Inviting guests emails new attendees; never retry automatically.
            Idempotency::Once,
            MUTATION_TIMEOUT,
            convert::invite_guests_request(&acting_user, params),
            |request| {
                let mut client = self.mutations.clone();
                async move { client.invite_guests(request).await }
            },
        )
        .await?;
        Ok(required(answer.event, "event")?.try_into()?)
    }

    async fn copy_shared_event(
        &self,
        acting_user: MacroUserIdStr<'static>,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
    ) -> Result<CalendarEvent, CalendarRpcError> {
        let answer = unary(
            method(CALENDAR_MUTATIONS, "CopySharedEvent"),
            // Copying creates a new provider snapshot; never retry automatically.
            Idempotency::Once,
            MUTATION_TIMEOUT,
            convert::copy_shared_event_request(&acting_user, event_id, calendar_id),
            |request| {
                let mut client = self.mutations.clone();
                async move { client.copy_shared_event(request).await }
            },
        )
        .await?;
        Ok(required(answer.event, "event")?.try_into()?)
    }

    async fn respond_to_join_request(
        &self,
        acting_user: MacroUserIdStr<'static>,
        request_id: Uuid,
        accept: bool,
    ) -> Result<CalendarJoinRequest, CalendarRpcError> {
        let answer = unary(
            method(CALENDAR_MUTATIONS, "RespondToJoinRequest"),
            // Accepting sends an invitation via the provider; never retry automatically.
            Idempotency::Once,
            MUTATION_TIMEOUT,
            convert::respond_to_join_request_request(&acting_user, request_id, accept),
            |request| {
                let mut client = self.mutations.clone();
                async move { client.respond_to_join_request(request).await }
            },
        )
        .await?;
        Ok(required(answer.join_request, "join_request")?.try_into()?)
    }
}

impl SchedulingAdministration for CalendarRpcClient {
    type Error = CalendarRpcError;

    async fn get_settings(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
    ) -> Result<Profile, CalendarRpcError> {
        let answer = unary(
            method(SCHEDULING_ADMINISTRATION, "GetSettings"),
            Idempotency::Idempotent,
            SCHEDULING_TIMEOUT,
            convert::get_settings_request(&acting_user, team_id),
            |request| {
                let mut client = self.scheduling.clone();
                async move { client.get_settings(request).await }
            },
        )
        .await?;
        Ok(required(answer.profile, "profile")?.try_into()?)
    }

    async fn save_settings(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
        profile: Profile,
    ) -> Result<Profile, CalendarRpcError> {
        let answer = unary(
            method(SCHEDULING_ADMINISTRATION, "SaveSettings"),
            // Optimistic concurrency on `profile.revision` makes save safe to retry.
            Idempotency::Idempotent,
            SCHEDULING_TIMEOUT,
            convert::save_settings_request(&acting_user, team_id, profile),
            |request| {
                let mut client = self.scheduling.clone();
                async move { client.save_settings(request).await }
            },
        )
        .await?;
        Ok(required(answer.profile, "profile")?.try_into()?)
    }

    async fn list_bookings_in_range(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<Booking>, CalendarRpcError> {
        let answer = unary(
            method(SCHEDULING_ADMINISTRATION, "ListBookingsInRange"),
            Idempotency::Idempotent,
            SCHEDULING_TIMEOUT,
            convert::list_bookings_in_range_request(&acting_user, team_id, from, to),
            |request| {
                let mut client = self.scheduling.clone();
                async move { client.list_bookings_in_range(request).await }
            },
        )
        .await?;
        Ok(answer
            .bookings
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, _>>()?)
    }

    async fn get_booking_insights(
        &self,
        acting_user: MacroUserIdStr<'static>,
        team_id: Option<Uuid>,
        query: InsightQuery,
    ) -> Result<BookingInsights, CalendarRpcError> {
        let answer = unary(
            method(SCHEDULING_ADMINISTRATION, "GetBookingInsights"),
            Idempotency::Idempotent,
            SCHEDULING_TIMEOUT,
            convert::get_booking_insights_request(&acting_user, team_id, query),
            |request| {
                let mut client = self.scheduling.clone();
                async move { client.get_booking_insights(request).await }
            },
        )
        .await?;
        Ok(required(answer.insights, "insights")?.try_into()?)
    }

    async fn change_booking(
        &self,
        acting_user: MacroUserIdStr<'static>,
        booking_id: Uuid,
        change: BookingChange,
    ) -> Result<Booking, CalendarRpcError> {
        let answer = unary(
            method(SCHEDULING_ADMINISTRATION, "ChangeBooking"),
            // Lifecycle transitions write the host calendar and notify attendees;
            // never retry automatically.
            Idempotency::Once,
            SCHEDULING_TIMEOUT,
            convert::change_booking_request(&acting_user, booking_id, change),
            |request| {
                let mut client = self.scheduling.clone();
                async move { client.change_booking(request).await }
            },
        )
        .await?;
        Ok(required(answer.booking, "booking")?.try_into()?)
    }

    async fn list_host_replacement_slots(
        &self,
        acting_user: MacroUserIdStr<'static>,
        booking_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<Slot>, CalendarRpcError> {
        let answer = unary(
            method(SCHEDULING_ADMINISTRATION, "ListHostReplacementSlots"),
            Idempotency::Idempotent,
            SCHEDULING_TIMEOUT,
            convert::list_host_replacement_slots_request(&acting_user, booking_id, date),
            |request| {
                let mut client = self.scheduling.clone();
                async move { client.list_host_replacement_slots(request).await }
            },
        )
        .await?;
        Ok(answer
            .slots
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, _>>()?)
    }
}

/// Switching an event to a Macro call mints a meeting link before patching, and
/// attaching a provider conference mints a fresh provider `requestId` per
/// attempt, so either must be sent once; ordinary patches and conference
/// removal are safe to replay.
pub(crate) fn update_event_idempotency(params: &UpdateEventParams) -> Idempotency {
    let creates_conference = matches!(
        params.patch.conference,
        Some(
            ConferenceChange::ProviderDefault
                | ConferenceChange::GoogleMeet
                | ConferenceChange::MicrosoftTeams
        )
    );
    if params.macro_call || creates_conference {
        Idempotency::Once
    } else {
        Idempotency::Idempotent
    }
}
