//! Invitation use cases. Guests receive room credentials used for active-session chat;
//! signed-in attendees also receive call-only Comment access for saved discussions.

use super::*;
use crate::domain::meetings::{
    CreateMeetingRequest, GuestId, GuestJoinRequest, Meeting, MeetingCallAllocation, MeetingToken,
};
use rootcause::compat::boxed_error::IntoBoxedError;
use tracing::Instrument;

impl<
    R: CallRepository + Clone,
    C: CallRtcClient,
    Cn: ConnectionService,
    E: EntityAccessService,
    N: NotificationIngress,
    S: RecordingStorage,
    Sm: CallSummarizer + Clone,
    V: VoipPushSender,
    Vr: VoiceRepository + Clone,
    B: MacroEventBroker + Clone,
> CallServiceImpl<R, C, Cn, E, N, S, Sm, V, Vr, B>
{
    /// Webhooks can beat the startup API response, especially if a call ends
    /// immediately. Correlate the egress with the session that ran in its
    /// room, live or ended, including channel sessions.
    #[tracing::instrument(err, skip_all)]
    pub(super) async fn link_meeting_recording_webhook(
        &self,
        room_name: Option<&str>,
        egress_id: Option<&str>,
    ) -> Result<(), CallError> {
        let (Some(room_name), Some(egress_id)) = (room_name, egress_id) else {
            return Ok(());
        };
        let live = self
            .repo
            .get_call_by_room_name(room_name)
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        let call_id = match live {
            Some(call) => Some(call.id),
            None => self
                .repo
                .get_ended_session_call(room_name)
                .await
                .map_err(|e| CallError::Internal(e.into()))?,
        };
        if let Some(call_id) = call_id {
            self.repo
                .attach_meeting_recording(&call_id, room_name, egress_id)
                .await
                .map_err(|e| CallError::Internal(e.into()))?;
        }
        Ok(())
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn email_invitation(
        &self,
        actor: MacroUserIdStr<'_>,
        token: MeetingToken,
        email: String,
    ) -> Result<(), CallError> {
        let meeting = self.resolve_invitation(&token).await?;
        if meeting.user_id != actor.as_ref() {
            return Err(CallError::Forbidden(
                "Only the meeting owner can send invitations".to_string(),
            ));
        }
        // Email invitations admit guests; channel calls require Macro accounts.
        if meeting.channel_id.is_some() {
            return Err(CallError::Forbidden(
                "Channel calls cannot be shared with people outside Macro".to_string(),
            ));
        }
        let email = email.trim().to_lowercase();
        let recipient = MacroUserIdStr::try_from_email(&email)
            .map_err(|_| CallError::InvalidRequest("Enter a valid email address".to_string()))?
            .into_owned();
        self.notification_ingress
            .send_notification(
                SendNotificationRequestBuilder {
                    notification_entity: model_entity::EntityType::User
                        .with_entity_string(actor.to_string()),
                    secondary_notification_entity: None,
                    notification: invite_email::CallInvite {
                        title: meeting.title,
                        share_token: token.into(),
                        invited_by: actor.clone().into_owned(),
                        recipient_email: email,
                    },
                    sender_id: Some(actor),
                    recipient_ids: std::collections::HashSet::from([recipient]),
                }
                .into_request()
                .with_email(),
            )
            .await
            .map_err(|error| {
                CallError::Internal(anyhow::Error::from_boxed(error.into_boxed_error()))
            })?;
        Ok(())
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn create_invitation(
        &self,
        actor: MacroUserIdStr<'_>,
        request: CreateMeetingRequest,
    ) -> Result<Meeting, CallError> {
        let request = request.validate()?;
        let meeting = self
            .repo
            .create_meeting(Meeting {
                id: Uuid::now_v7(),
                share_token: MeetingToken::generate(),
                title: request.title.unwrap_or_else(|| "Macro call".to_string()),
                scheduled_start: request.scheduled_start,
                scheduled_end: request.scheduled_end,
                channel_id: None,
                channel_call_id: None,
                call_id: None,
                user_id: actor.to_string(),
            })
            .await?;
        if let Some(id) = request.preparation_id {
            self.repo
                .claim_meeting_preparation(&id, actor.as_ref(), &meeting.id)
                .await?;
        }
        Ok(meeting)
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn prepare_invitation_room(
        &self,
        actor: MacroUserIdStr<'_>,
    ) -> Result<MeetingPreparation, CallError> {
        let preparation = MeetingPreparation {
            id: Uuid::now_v7(),
            // Starts before the RTC request, so the server never advertises a
            // longer lifetime than the provider's five-minute empty timeout.
            expires_at: chrono::Utc::now() + chrono::Duration::minutes(5),
        };
        self.repo
            .insert_meeting_preparation(actor.as_ref(), &preparation)
            .await?;
        if let Err(error) = self
            .rtc_client
            .prepare_room(&preparation.id.to_string())
            .await
        {
            self.repo
                .cancel_meeting_preparation(&preparation.id, actor.as_ref())
                .await?;
            return Err(CallError::Internal(error));
        }
        Ok(preparation)
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn cancel_invitation_room(
        &self,
        actor: MacroUserIdStr<'_>,
        id: Uuid,
    ) -> Result<(), CallError> {
        if self
            .repo
            .cancel_meeting_preparation(&id, actor.as_ref())
            .await?
        {
            self.rtc_client
                .delete_room(&id.to_string())
                .await
                .inspect_err(
                    |error| tracing::warn!(error=?error, "failed to delete unused meeting room"),
                )
                .ok();
        }
        Ok(())
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn share_invitation(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Meeting, CallError> {
        let call_id = Uuid::parse_str(&receipt.entity().entity_id)
            .map_err(|_| CallError::InvalidRequest("Invalid call id".to_string()))?;
        let record = self
            .repo
            .get_call_record_by_call_id(&call_id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound(call_id.to_string()))?;
        if let Some(meeting) = self.repo.get_meeting_for_call(&call_id, false).await? {
            // Channel links only describe the pinned active session.
            if meeting.channel_id.is_none() || record.is_active {
                return self.resolve_invitation(&meeting.share_token).await;
            }
        }
        if !record.is_active {
            return Err(CallError::NotFound("This call has ended".to_string()));
        }
        if record.channel_id.is_none() {
            return Err(CallError::NotFound("meeting".to_string()));
        }
        self.repo
            .create_meeting(Meeting {
                id: Uuid::now_v7(),
                share_token: MeetingToken::generate(),
                title: "Macro call".to_string(),
                scheduled_start: None,
                scheduled_end: None,
                channel_id: record.channel_id,
                channel_call_id: Some(call_id),
                call_id: Some(call_id),
                user_id: record.created_by,
            })
            .await
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn resolve_invitation(
        &self,
        token: &MeetingToken,
    ) -> Result<Meeting, CallError> {
        let meeting = self
            .repo
            .get_meeting(token)
            .await?
            .ok_or_else(|| CallError::NotFound("meeting".to_string()))?;
        if meeting.channel_call_id.is_some() && meeting.call_id != meeting.channel_call_id {
            return Err(CallError::NotFound("This call has ended".to_string()));
        }
        Ok(meeting)
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn preview_invitation(
        &self,
        token: MeetingToken,
        actor: Option<MacroUserIdStr<'_>>,
    ) -> Result<crate::domain::meetings::MeetingParticipants, CallError> {
        use crate::domain::meetings::{MeetingParticipant, MeetingParticipants};

        let meeting = self.resolve_invitation(&token).await?;
        if meeting.channel_id.is_some() && actor.is_none() {
            return Err(CallError::Forbidden(
                "Sign in to view this call".to_string(),
            ));
        }
        let mut participants = Vec::new();
        let Some(call_id) = meeting.call_id else {
            return Ok(MeetingParticipants { participants });
        };
        let Some(call) = self
            .repo
            .get_call_by_id(&call_id)
            .await
            .map_err(|error| CallError::Internal(error.into()))?
        else {
            return Ok(MeetingParticipants { participants });
        };
        let connected = self
            .rtc_client
            .list_meeting_participants(&call.room_name)
            .await
            .map_err(CallError::Internal)?
            .unwrap_or_default();
        for participant in connected {
            if let Ok(user) = MacroUserIdStr::parse_from_str(&participant.identity) {
                let display_name = self
                    .repo
                    .get_user_display_name(user.copied())
                    .await
                    .map_err(|error| CallError::Internal(error.into()))?
                    .unwrap_or_else(|| "Macro user".to_string());
                let avatar_url = self
                    .repo
                    .get_user_profile_picture(user)
                    .await
                    .map_err(|error| CallError::Internal(error.into()))?;
                participants.push(MeetingParticipant {
                    display_name,
                    avatar_url,
                });
            } else if GuestId::parse_rtc_identity(&participant.identity).is_some() {
                participants.push(MeetingParticipant {
                    display_name: if participant.name.trim().is_empty() {
                        "Guest".to_string()
                    } else {
                        participant.name
                    },
                    avatar_url: None,
                });
            }
        }
        participants.sort_by(|a, b| a.display_name.cmp(&b.display_name));
        Ok(MeetingParticipants { participants })
    }

    #[tracing::instrument(
        err,
        skip_all,
        fields(
            call.id = tracing::field::Empty,
            call.room = tracing::field::Empty,
            call.session = tracing::field::Empty,
        )
    )]
    pub(super) async fn prepare_meeting_call(
        &self,
        meeting: &Meeting,
    ) -> Result<MeetingCallAllocation, CallError> {
        let allocation = self.allocate_meeting_session(meeting).await?;
        let call = allocation.call();
        let span = tracing::Span::current();
        span.record("call.id", tracing::field::display(call.id));
        span.record("call.room", call.room_name.as_str());
        span.record("call.session", allocation.kind());
        Ok(allocation)
    }

    /// The live session a meeting join enters: the one already live, or a
    /// new one that starts or resumes the meeting's call.
    async fn allocate_meeting_session(
        &self,
        meeting: &Meeting,
    ) -> Result<MeetingCallAllocation, CallError> {
        if let Some(call_id) = meeting.call_id
            && let Some(call) = self
                .repo
                .get_call_by_id(&call_id)
                .await
                .map_err(|e| CallError::Internal(e.into()))?
        {
            return Ok(MeetingCallAllocation::Joined(call));
        }
        let preparation = self.repo.get_meeting_preparation(&meeting.id).await?;
        let candidate_id = preparation
            .as_ref()
            .map_or_else(Uuid::now_v7, |room| room.id);
        let candidate_room = candidate_id.to_string();
        if preparation.is_none() {
            self.rtc_client
                .create_room(&candidate_room)
                .await
                .map_err(CallError::Internal)?;
        }
        let recording = self.owner_recording_settings(&meeting.user_id).await?;
        let allocated = self
            .repo
            .get_or_create_meeting_call(&meeting.id, &candidate_id, recording)
            .await;
        // The candidate room hosts the session this request opened; a join
        // that lost the race, or failed, leaves it unused.
        let opened = matches!(&allocated, Ok(allocation) if allocation.opened_session());
        if !opened && preparation.is_none() {
            self.rtc_client
                .delete_room(&candidate_room)
                .await
                .inspect_err(
                    |error| tracing::error!(error=?error, "failed to remove unused meeting room"),
                )
                .ok();
        }
        let allocation = allocated?;
        let call = allocation.call();
        if let MeetingCallAllocation::Started(call) = &allocation {
            // A resumed call already started once: its consumers (activity,
            // `call_started` routines) must not see a second start.
            let created_by = MacroUserIdStr::parse_from_str(&call.created_by)
                .map_err(|error| CallError::Internal(error.into()))?
                .into_owned();
            self.publish_call_event(&CallMacroEvent::started(CallStartedMetadata {
                call_id: call.id,
                channel_id: None,
                created_by,
                created_at: call.created_at,
                recording_enabled: self.records(recording),
            }));
        }
        if allocation.opened_session() {
            let mut metadata = CallNotificationMetadata::new(call.id, None);
            metadata.created_by = Some(call.created_by.clone());
            self.publish_call_notification(CallNotificationEvent::Started(metadata));
            // Token issuance needs a room, not a running recorder or agent.
            // Only the allocation winner schedules these best-effort services.
            let rtc = self.rtc_client.clone();
            let repo = self.repo.clone();
            let config = self.egress_s3_config.clone();
            // A resumed call keeps the choices it started with and any stop
            // its owner never undid, not the owner's current settings.
            let recording = match &allocation {
                MeetingCallAllocation::Resumed(call) => self.resumed_recording(call).await,
                _ => recording,
            };
            let started_call = call.clone();
            let span = tracing::info_span!(
                "start_meeting_media",
                call_id = %call.id,
                call.room = %call.room_name,
                call.recording_enabled = tracing::field::Empty,
            );
            tokio::spawn(
                async move {
                    super::recording::start_recording_and_transcription(
                        &repo,
                        rtc.as_ref(),
                        &started_call,
                        config.as_ref(),
                        recording,
                    )
                    .await;
                }
                .instrument(span),
            );
        }
        Ok(allocation)
    }

    /// What a resumed session starts recording with: the call's own choices,
    /// and nothing while its owner's stop holds. A failed read counts as
    /// stopped, like the first agent's dispatch.
    async fn resumed_recording(&self, call: &Call) -> CallRecordingSettings {
        match self.repo.get_call_recording(&call.id).await {
            Ok(Some(state)) => CallRecordingSettings {
                recording_enabled: state.is_recording(),
                require_consent: state.settings.require_consent,
            },
            Ok(None) => CallRecordingSettings {
                recording_enabled: false,
                require_consent: false,
            },
            Err(error) => {
                tracing::error!(error=?error, "failed to read a resumed call's recording");
                CallRecordingSettings {
                    recording_enabled: false,
                    require_consent: false,
                }
            }
        }
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn join_invitation(
        &self,
        token: MeetingToken,
        actor: MacroUserIdStr<'_>,
        request: JoinCallRequest,
        credential_is_program: bool,
        agent_attributed: bool,
    ) -> Result<CallTokenResponse, CallError> {
        let meeting = self.resolve_invitation(&token).await?;
        if matches!(request.on_other_call, OnOtherCall::Fail)
            && let Some((other_id, _)) = self
                .repo
                .find_active_call_for_user(actor.copied())
                .await
                .map_err(|e| CallError::Internal(e.into()))?
            && meeting.call_id != Some(other_id)
        {
            return Err(CallError::InOtherCall);
        }
        if agent_attributed {
            let active = match meeting.call_id {
                Some(call_id) => self
                    .repo
                    .get_call_by_id(&call_id)
                    .await
                    .map_err(|e| CallError::Internal(e.into()))?
                    .is_some(),
                None => false,
            };
            if !active {
                return Err(CallError::Forbidden(
                    "an agent-attributed start requires approval".to_string(),
                ));
            }
        }
        let allocation = self.prepare_meeting_call(&meeting).await?;
        let started = allocation.opened_session();
        let call = allocation.call().clone();
        let recording = self
            .recording_for_participant(&call, actor.as_ref())
            .await?;
        if let Some((other_id, _)) = self
            .repo
            .find_active_call_for_user(actor.copied())
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            && other_id != call.id
        {
            if matches!(request.on_other_call, OnOtherCall::Fail) {
                return Err(CallError::InOtherCall);
            }
            self.leave_other_active_call(actor.copied(), call.id)
                .await?;
        }
        if !request.replace {
            let connected = self
                .rtc_client
                .list_participant_identities(&call.room_name)
                .await
                .map_err(CallError::Internal)?
                .unwrap_or_default();
            if connected.iter().any(|identity| identity == actor.as_ref()) {
                return Err(CallError::AlreadyConnected);
            }
        }
        match self
            .repo
            .add_meeting_participant(&call.id, actor.copied())
            .await
        {
            Ok(_) => {
                self.publish_call_attendance(call.id, actor.copied());
                self.publish_call_record_change(&call, "call_participant_joined");
            }
            Err(AddParticipantError::UserAlreadyActive) => {
                return Err(CallError::InOtherCall);
            }
            Err(AddParticipantError::Repository(error)) => return Err(CallError::Internal(error)),
        }
        let agent = if credential_is_program {
            self.repo
                .is_agent_account(actor.as_ref())
                .await
                .map_err(|e| CallError::Internal(e.into()))?
        } else {
            false
        };
        let rtc_token = if agent || credential_is_program {
            let client = if agent { "agent" } else { "api_key" };
            self.repo
                .set_participant_client(&call.id, actor.as_ref(), client)
                .await
                .map_err(|e| CallError::Internal(e.into()))?;
            self.rtc_client
                .generate_program_token(
                    &call.room_name,
                    actor.copied(),
                    client,
                    request.name.clone(),
                )
                .await
        } else {
            // A person may rejoin a row a program of theirs marked. Reset it, or
            // the program-only rule could end the call while they're in it.
            self.repo
                .set_participant_client(&call.id, actor.as_ref(), "person")
                .await
                .map_err(|e| CallError::Internal(e.into()))?;
            match request.name.as_deref() {
                Some(name) => {
                    self.rtc_client
                        .generate_named_token(&call.room_name, actor.copied(), name)
                        .await
                }
                None => {
                    self.rtc_client
                        .generate_token(&call.room_name, actor.copied())
                        .await
                }
            }
        }
        .map_err(CallError::Internal)?;
        self.send_meeting_answered_event(meeting.id, call.id, actor.copied())
            .await;
        Ok(CallTokenResponse {
            started,
            call_id: call.id,
            channel_id: call.channel_id,
            token: rtc_token,
            room_name: call.room_name,
            server_url: self.server_url.clone(),
            participant_id: actor.to_string(),
            share_token: Some(token.into()),
            recording_enabled: recording.recording_enabled,
            consent_required: recording.consent_required,
            can_stop_recording: recording.can_stop,
            recording_stopped: recording.stopped,
            can_resume_recording: recording.can_resume,
        })
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn join_guest_invitation(
        &self,
        token: MeetingToken,
        request: GuestJoinRequest,
    ) -> Result<CallTokenResponse, CallError> {
        let name = request.validate()?;
        let meeting = self.resolve_invitation(&token).await?;
        // A channel link cannot grant access to non-account guests.
        if meeting.channel_id.is_some() {
            return Err(CallError::Forbidden(
                "Sign in to join this call".to_string(),
            ));
        }
        let allocation = self.prepare_meeting_call(&meeting).await?;
        let started = allocation.opened_session();
        let call = allocation.call().clone();
        let guest_id = GuestId::generate();
        // Read before the guest is admitted, so a failed read admits no one.
        let recording = self
            .recording_for_participant(&call, &guest_id.to_string())
            .await?;
        // Lock and persist before minting so a join racing archival fails here.
        self.repo.add_guest(&call.id, guest_id, &name).await?;
        let rtc_token = match self
            .rtc_client
            .generate_guest_token(&call.room_name, guest_id, &name)
            .await
        {
            Ok(token) => token,
            Err(error) => {
                // This guest never connected, so no webhook can release its row.
                self.repo
                    .reconcile_guest(&call.id, guest_id, false)
                    .await
                    .inspect_err(|e| tracing::error!(error=?e, "failed to release unminted guest"))
                    .ok();
                return Err(CallError::Internal(error));
            }
        };
        self.publish_call_record_change(&call, "call_participant_joined");
        Ok(CallTokenResponse {
            started,
            call_id: call.id,
            channel_id: call.channel_id,
            token: rtc_token,
            room_name: call.room_name,
            server_url: self.server_url.clone(),
            participant_id: guest_id.to_string(),
            share_token: Some(token.into()),
            recording_enabled: recording.recording_enabled,
            consent_required: recording.consent_required,
            can_stop_recording: recording.can_stop,
            recording_stopped: recording.stopped,
            can_resume_recording: recording.can_resume,
        })
    }

    /// Leave the user's other active call and archive it if empty.
    #[tracing::instrument(err, skip(self))]
    pub(super) async fn leave_other_active_call(
        &self,
        user_id: MacroUserIdStr<'_>,
        joining: Uuid,
    ) -> Result<(), CallError> {
        let Some((other_call_id, _)) = self
            .repo
            .find_active_call_for_user(user_id.copied())
            .await
            .map_err(|e| CallError::Internal(e.into()))?
        else {
            return Ok(());
        };
        if other_call_id == joining {
            return Ok(());
        }
        let other = self
            .repo
            .get_call_by_id(&other_call_id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound(other_call_id.to_string()))?;
        self.repo
            .remove_participant(&other.id, user_id.copied())
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        let mut metadata = CallNotificationMetadata::new(other.id, other.channel_id);
        metadata.identity = Some(user_id.to_string());
        metadata.user_id = Some(user_id.to_string());
        self.publish_call_notification(CallNotificationEvent::ParticipantLeft(metadata));
        // Archiving closes this room to future joins. Its whole-room teardown
        // can then run independently without kicking a later rejoin.
        let ended = self.finish_empty_call(&other).await;
        self.publish_call_record_change(&other, "call_participant_left");
        if ended? {
            return Ok(());
        }
        // Best-effort: a stale participation has no RTC session to end.
        self.rtc_client
            .remove_participant(&other.room_name, user_id)
            .await
            .inspect_err(|error| {
                tracing::warn!(error=?error, "failed to remove participant from previous call room")
            })
            .ok();
        Ok(())
    }

    #[tracing::instrument(err, skip_all, fields(call.id = %call.id, call.room = %call.room_name))]
    pub(super) async fn finish_empty_call(&self, call: &Call) -> Result<bool, CallError> {
        let remaining = self
            .repo
            .get_participant_count(&call.id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        let archive = if remaining == 0 {
            self.repo
                .archive_call_if_empty(&call.id, &call.room_name)
                .await
        } else {
            self.repo
                .archive_call_if_program_only(&call.id, &call.room_name)
                .await
        };
        let archived = match archive {
            Ok(Some(archived)) => archived,
            Ok(None) => return Ok(false),
            Err(CallError::NotFound(_)) => return Ok(true),
            Err(error) => return Err(error),
        };
        self.publish_archived_call_event(&archived, CallArchiveReason::LastParticipantLeft);
        self.spawn_summarize_call(archived.call_id);
        self.spawn_process_voices_for_call(archived.call_id);
        let rtc = self.rtc_client.clone();
        let room_name = call.room_name.clone();
        // The archive read the session's recorder under its lock; `call` may
        // predate the recorder's attachment.
        let egress_id = archived.egress_id.clone();
        tokio::spawn(
            async move {
                if let Some(egress_id) = egress_id {
                    rtc.stop_egress(&egress_id)
                        .await
                        .inspect_err(|error| tracing::error!(error=?error, "failed to stop egress"))
                        .ok();
                }
                rtc.delete_room(&room_name)
                    .await
                    .inspect_err(|error| tracing::error!(error=?error, "failed to delete RTC room"))
                    .ok();
            }
            .instrument(tracing::info_span!(
                "finish_meeting_media",
                call_id = %call.id,
                call.room = %call.room_name
            )),
        );
        self.send_call_event(
            &archived.channel_id,
            "call_ended",
            &serde_json::json!({
                "channel_id": archived.channel_id, "call_id": archived.call_id,
            }),
            None,
        )
        .await;
        Ok(true)
    }

    #[tracing::instrument(err, skip_all)]
    pub(super) async fn leave_invitation(
        &self,
        token: MeetingToken,
        bearer: &str,
    ) -> Result<LeaveCallResponse, CallError> {
        let verified = self
            .rtc_client
            .verify_access_token(bearer)
            .map_err(|_| CallError::Auth)?;
        // A cancelled invitation must still permit connected participants to leave.
        let room = verified.room.ok_or(CallError::Auth)?;
        let call = self
            .repo
            .get_call_by_room_name(&room)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound("call".to_string()))?;
        let meeting = self
            .repo
            .get_meeting_for_call(&call.id, true)
            .await?
            .ok_or(CallError::Auth)?;
        if !bool::from(
            meeting
                .share_token
                .as_str()
                .as_bytes()
                .ct_eq(token.as_str().as_bytes()),
        ) {
            return Err(CallError::Auth);
        }
        if let Some(guest_id) = GuestId::parse_rtc_identity(&verified.identity) {
            self.repo.reconcile_guest(&call.id, guest_id, false).await?;
            let mut metadata = CallNotificationMetadata::new(call.id, call.channel_id);
            metadata.identity = Some(guest_id.to_string());
            self.publish_call_notification(CallNotificationEvent::ParticipantLeft(metadata));
            let ended = self.finish_empty_call(&call).await;
            self.publish_call_record_change(&call, "call_participant_left");
            if ended? {
                return Ok(LeaveCallResponse { call_ended: true });
            }
            self.rtc_client
                .remove_guest(&room, guest_id)
                .await
                .map_err(CallError::Internal)?;
        } else {
            let identity =
                MacroUserIdStr::parse_from_str(&verified.identity).map_err(|_| CallError::Auth)?;
            self.repo
                .remove_participant(&call.id, identity.copied())
                .await
                .map_err(|e| CallError::Internal(e.into()))?;
            let mut metadata = CallNotificationMetadata::new(call.id, call.channel_id);
            metadata.identity = Some(identity.to_string());
            metadata.user_id = Some(identity.to_string());
            self.publish_call_notification(CallNotificationEvent::ParticipantLeft(metadata));
            let ended = self.finish_empty_call(&call).await;
            self.publish_call_record_change(&call, "call_participant_left");
            if ended? {
                return Ok(LeaveCallResponse { call_ended: true });
            }
            // Keep nonempty-room removal ordered with a later rejoin using
            // this same identity; a detached remove could kick the new session.
            self.rtc_client
                .remove_participant(&room, identity)
                .await
                .map_err(CallError::Internal)?;
        }
        Ok(LeaveCallResponse { call_ended: false })
    }
}

/// A late recorder must be attached before stopping so its completion webhook
/// can find the archived record. Any failed attachment must also stop egress.
#[tracing::instrument(skip_all, fields(%call_id))]
pub(super) async fn start_meeting_recording<R: CallRepository, C: CallRtcClient>(
    repo: &R,
    rtc: &C,
    call_id: Uuid,
    room_name: &str,
    config: Option<&EgressS3Config>,
) {
    let Some(config) = config else {
        return;
    };
    let egress_id = match rtc.start_room_composite_egress(room_name, config).await {
        Ok(id) => id,
        Err(error) => {
            tracing::error!(error=?error, "failed to record meeting");
            return;
        }
    };
    // A live row in another room is a later session of a resumed meeting:
    // this recorder's session has ended.
    let active = match repo
        .attach_meeting_recording(&call_id, room_name, &egress_id)
        .await
    {
        Ok(true) => match repo.get_call_by_id(&call_id).await {
            Ok(call) => call.is_some_and(|call| call.room_name == room_name),
            Err(error) => {
                tracing::error!(error=?error, "failed to confirm meeting is still active");
                false
            }
        },
        Ok(false) => false,
        Err(error) => {
            tracing::error!(error=?error, "failed to attach meeting recording");
            false
        }
    };
    if !active {
        rtc.stop_egress(&egress_id)
            .await
            .inspect_err(
                |error| tracing::error!(error=?error, "failed to stop late meeting recording"),
            )
            .ok();
    }
}
