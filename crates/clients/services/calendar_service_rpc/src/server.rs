//! The server side: [`add_services`] puts the calendar service's
//! [`CalendarMutations`] and [`SchedulingAdministration`] implementations on a
//! `macro_rpc` server. Only a certificate of the internal CA gets a connection;
//! each call then checks that the service its certificate names may make it
//! ([`Rpc::allows`]), and answers a bare `PERMISSION_DENIED` (no domain code:
//! a deployment fault, not the user's) otherwise. Every message is converted
//! (malformed input answers `INVALID_ARGUMENT` with
//! [`ErrorCode::InvalidInput`](crate::ErrorCode::InvalidInput)), and every
//! [`ErrorResponse`] becomes a status carrying its code.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::{PeerIdentity, ServerBuilder};
use prost::Message as _;
use tonic::{Request, Response, Status};

use crate::caller::{CallerService, Rpc};
use crate::convert;
use crate::errors::{CalendarErrors, ErrorCode, ErrorResponse};
use crate::generated as proto;
use crate::generated::calendar_mutations_server::CalendarMutationsServer;
use crate::generated::scheduling_administration_server::SchedulingAdministrationServer;
use crate::service::{CalendarMutations, SchedulingAdministration};

/// Largest message either side encodes or decodes.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// `$service`, a generated server, with the message limits and the compression
/// both sides use.
macro_rules! configured {
    ($service:expr) => {{
        let mut service = $service
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES);
        for encoding in macro_rpc::COMPRESSION {
            service = service
                .accept_compressed(encoding)
                .send_compressed(encoding);
        }
        service
    }};
}

/// Serve `mutations` and `scheduling` on `server` (with the proto's
/// descriptors, for reflection).
pub fn add_services<Mutations, Scheduling>(
    server: ServerBuilder,
    mutations: Arc<Mutations>,
    scheduling: Arc<Scheduling>,
) -> ServerBuilder
where
    Mutations: CalendarMutations<Error = ErrorResponse>,
    Scheduling: SchedulingAdministration<Error = ErrorResponse>,
{
    server
        .add_service(configured!(CalendarMutationsServer::new(Adapter {
            inner: mutations,
        })))
        .add_service(configured!(SchedulingAdministrationServer::new(Adapter {
            inner: scheduling,
        })))
        .descriptor_set(crate::generated::FILE_DESCRIPTOR_SET)
}

fn status(error: ErrorResponse) -> Status {
    error_status::<CalendarErrors>(error.code, error.message)
}

/// Refuse `request` unless its connection's certificate names a service that
/// may make `rpc`.
fn authorize<Message>(request: &Request<Message>, rpc: Rpc) -> Result<(), Status> {
    let Some(peer) = PeerIdentity::of(request) else {
        return Err(refused(rpc, "the connection names no caller"));
    };
    let caller = CallerService::from_identity(peer.as_str()).map_err(|unknown| {
        tracing::warn!(identity = %peer.as_str(), rpc = <&str>::from(rpc), "unknown rpc caller");
        refused(rpc, &unknown.to_string())
    })?;
    if !rpc.allows(caller) {
        tracing::warn!(
            caller = <&str>::from(caller),
            rpc = <&str>::from(rpc),
            "rpc caller not allowed"
        );
        return Err(refused(
            rpc,
            &format!("{} may not call it", <&str>::from(caller)),
        ));
    }
    Ok(())
}

/// A refused caller is a deployment fault (a certificate or a policy row),
/// never the user's: it carries no domain code.
fn refused(rpc: Rpc, why: &str) -> Status {
    Status::permission_denied(format!("{}: {why}", <&str>::from(rpc)))
}

fn malformed(error: ConversionError) -> Status {
    invalid_argument::<CalendarErrors>(&error)
}

/// A generated server's adapter to one trait.
struct Adapter<Inner> {
    inner: Arc<Inner>,
}

#[tonic::async_trait]
impl<Mutations> proto::calendar_mutations_server::CalendarMutations for Adapter<Mutations>
where
    Mutations: CalendarMutations<Error = ErrorResponse>,
{
    async fn create_event(
        &self,
        request: Request<proto::CreateEventRequest>,
    ) -> Result<Response<proto::EventResponse>, Status> {
        authorize(&request, Rpc::CreateEvent)?;
        let (acting_user, params) =
            convert::parse_create_event_request(request.into_inner()).map_err(malformed)?;
        let event = self
            .inner
            .create_event(acting_user, params)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::EventResponse {
            event: Some(event.into()),
        }))
    }

    async fn list_visible_calendars(
        &self,
        request: Request<proto::ListVisibleCalendarsRequest>,
    ) -> Result<Response<proto::ListVisibleCalendarsResponse>, Status> {
        authorize(&request, Rpc::ListVisibleCalendars)?;
        let acting_user = convert::parse_list_visible_calendars_request(request.into_inner())
            .map_err(malformed)?;
        let calendars = self
            .inner
            .list_visible_calendars(acting_user)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::ListVisibleCalendarsResponse {
            calendars: calendars.into_iter().map(Into::into).collect(),
        }))
    }

    async fn set_calendar_color(
        &self,
        request: Request<proto::SetCalendarColorRequest>,
    ) -> Result<Response<proto::SetCalendarColorResponse>, Status> {
        authorize(&request, Rpc::SetCalendarColor)?;
        let (acting_user, calendar_id, color) =
            convert::parse_set_calendar_color_request(request.into_inner()).map_err(malformed)?;
        self.inner
            .set_calendar_color(acting_user, calendar_id, color)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::SetCalendarColorResponse {}))
    }

    async fn update_event(
        &self,
        request: Request<proto::UpdateEventRequest>,
    ) -> Result<Response<proto::EventResponse>, Status> {
        authorize(&request, Rpc::UpdateEvent)?;
        let (acting_user, params) =
            convert::parse_update_event_request(request.into_inner()).map_err(malformed)?;
        let event = self
            .inner
            .update_event(acting_user, params)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::EventResponse {
            event: Some(event.into()),
        }))
    }

    async fn delete_event(
        &self,
        request: Request<proto::DeleteEventRequest>,
    ) -> Result<Response<proto::DeleteEventResponse>, Status> {
        authorize(&request, Rpc::DeleteEvent)?;
        let (acting_user, params) =
            convert::parse_delete_event_request(request.into_inner()).map_err(malformed)?;
        self.inner
            .delete_event(acting_user, params)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::DeleteEventResponse {}))
    }

    async fn respond_to_event(
        &self,
        request: Request<proto::RespondToEventRequest>,
    ) -> Result<Response<proto::EventResponse>, Status> {
        authorize(&request, Rpc::RespondToEvent)?;
        let (acting_user, params) =
            convert::parse_respond_to_event_request(request.into_inner()).map_err(malformed)?;
        let event = self
            .inner
            .respond_to_event(acting_user, params)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::EventResponse {
            event: Some(event.into()),
        }))
    }

    async fn invite_guests(
        &self,
        request: Request<proto::InviteGuestsRequest>,
    ) -> Result<Response<proto::EventResponse>, Status> {
        authorize(&request, Rpc::InviteGuests)?;
        let (acting_user, params) =
            convert::parse_invite_guests_request(request.into_inner()).map_err(malformed)?;
        let event = self
            .inner
            .invite_guests(acting_user, params)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::EventResponse {
            event: Some(event.into()),
        }))
    }

    async fn copy_shared_event(
        &self,
        request: Request<proto::CopySharedEventRequest>,
    ) -> Result<Response<proto::EventResponse>, Status> {
        authorize(&request, Rpc::CopySharedEvent)?;
        let (acting_user, event_id, calendar_id) =
            convert::parse_copy_shared_event_request(request.into_inner()).map_err(malformed)?;
        let event = self
            .inner
            .copy_shared_event(acting_user, event_id, calendar_id)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::EventResponse {
            event: Some(event.into()),
        }))
    }

    async fn respond_to_join_request(
        &self,
        request: Request<proto::RespondToJoinRequestRequest>,
    ) -> Result<Response<proto::RespondToJoinRequestResponse>, Status> {
        authorize(&request, Rpc::RespondToJoinRequest)?;
        let (acting_user, request_id, accept) =
            convert::parse_respond_to_join_request_request(request.into_inner())
                .map_err(malformed)?;
        let join_request = self
            .inner
            .respond_to_join_request(acting_user, request_id, accept)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::RespondToJoinRequestResponse {
            join_request: Some(join_request.into()),
        }))
    }
}

#[tonic::async_trait]
impl<Scheduling> proto::scheduling_administration_server::SchedulingAdministration
    for Adapter<Scheduling>
where
    Scheduling: SchedulingAdministration<Error = ErrorResponse>,
{
    async fn get_settings(
        &self,
        request: Request<proto::GetSettingsRequest>,
    ) -> Result<Response<proto::ProfileResponse>, Status> {
        authorize(&request, Rpc::GetSettings)?;
        let (acting_user, team_id) =
            convert::parse_get_settings_request(request.into_inner()).map_err(malformed)?;
        let profile = self
            .inner
            .get_settings(acting_user, team_id)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::ProfileResponse {
            profile: Some(profile.into()),
        }))
    }

    async fn save_settings(
        &self,
        request: Request<proto::SaveSettingsRequest>,
    ) -> Result<Response<proto::ProfileResponse>, Status> {
        authorize(&request, Rpc::SaveSettings)?;
        let (acting_user, team_id, profile) =
            convert::parse_save_settings_request(request.into_inner()).map_err(malformed)?;
        let profile = self
            .inner
            .save_settings(acting_user, team_id, profile)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::ProfileResponse {
            profile: Some(profile.into()),
        }))
    }

    async fn list_bookings_in_range(
        &self,
        request: Request<proto::ListBookingsInRangeRequest>,
    ) -> Result<Response<proto::ListBookingsInRangeResponse>, Status> {
        authorize(&request, Rpc::ListBookingsInRange)?;
        let convert::ParsedBookingsInRange {
            acting_user,
            team_id,
            from,
            to,
        } = convert::parse_list_bookings_in_range_request(request.into_inner())
            .map_err(malformed)?;
        let bookings = self
            .inner
            .list_bookings_in_range(acting_user, team_id, from, to)
            .await
            .map_err(status)?;
        let response = proto::ListBookingsInRangeResponse {
            bookings: bookings.into_iter().map(Into::into).collect(),
        };
        if response.encoded_len() > MAX_MESSAGE_BYTES {
            return Err(status(ErrorResponse::new(
                ErrorCode::InvalidInput,
                "Too many bookings in this date range to return at once; choose a shorter date range",
            )));
        }
        Ok(Response::new(response))
    }

    async fn get_booking_insights(
        &self,
        request: Request<proto::GetBookingInsightsRequest>,
    ) -> Result<Response<proto::BookingInsightsResponse>, Status> {
        authorize(&request, Rpc::GetBookingInsights)?;
        let (acting_user, team_id, query) =
            convert::parse_get_booking_insights_request(request.into_inner()).map_err(malformed)?;
        let insights = self
            .inner
            .get_booking_insights(acting_user, team_id, query)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::BookingInsightsResponse {
            insights: Some(insights.into()),
        }))
    }

    async fn change_booking(
        &self,
        request: Request<proto::ChangeBookingRequest>,
    ) -> Result<Response<proto::BookingResponse>, Status> {
        authorize(&request, Rpc::ChangeBooking)?;
        let (acting_user, booking_id, change) =
            convert::parse_change_booking_request(request.into_inner()).map_err(malformed)?;
        let booking = self
            .inner
            .change_booking(acting_user, booking_id, change)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::BookingResponse {
            booking: Some(booking.into()),
        }))
    }

    async fn list_host_replacement_slots(
        &self,
        request: Request<proto::ListHostReplacementSlotsRequest>,
    ) -> Result<Response<proto::ListHostReplacementSlotsResponse>, Status> {
        authorize(&request, Rpc::ListHostReplacementSlots)?;
        let (acting_user, booking_id, date) =
            convert::parse_list_host_replacement_slots_request(request.into_inner())
                .map_err(malformed)?;
        let slots = self
            .inner
            .list_host_replacement_slots(acting_user, booking_id, date)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::ListHostReplacementSlotsResponse {
            slots: slots.into_iter().map(Into::into).collect(),
        }))
    }
}
