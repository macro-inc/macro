//! Reconcile RTC presence after missed leave webhooks and archive empty calls.

use std::collections::HashSet;

use chrono::{DateTime, TimeDelta, Utc};

use super::*;
use crate::domain::meetings::GuestId;

/// An RTC room this new may still be waiting for its first connection.
pub(super) const RECONCILE_GRACE: TimeDelta = TimeDelta::minutes(2);

/// A start or join records its member when the RTC token is issued, before the
/// client connects. The web and native clients abandon a connection 15 seconds
/// after their token and leave, so a member still missing from the room after
/// this window is not coming (a closed tab, a crashed client). An agent's join
/// builds its voice session between token and connect and was not measured
/// against this window. A late connection is added back by its
/// `participant_joined` webhook.
pub(super) const CONNECT_GRACE: TimeDelta = TimeDelta::seconds(30);

impl<R, C, Cn, E, N, S, Sm, V, Vr, B> CallServiceImpl<R, C, Cn, E, N, S, Sm, V, Vr, B>
where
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
{
    /// Marks participants and guests who are no longer connected as left,
    /// then archives the call if that leaves it empty.
    #[tracing::instrument(err, skip(self, call), fields(call_id = %call.id))]
    pub(super) async fn reconcile_call(
        &self,
        call: &Call,
        now: DateTime<Utc>,
    ) -> Result<(), CallError> {
        let removed = self.drop_absent_members(call, now).await?;
        // A call created moments ago may not have anyone connected yet, unless
        // the room just showed that its members are gone.
        if removed || now - call.created_at >= RECONCILE_GRACE {
            self.finish_empty_call(call).await?;
        } else if now - call.created_at >= TimeDelta::seconds(60) {
            let has_participants = self
                .repo
                .get_participant_count(&call.id)
                .await
                .map_err(|e| CallError::Internal(e.into()))?
                > 0;
            if has_participants {
                self.finish_empty_call(call).await?;
            }
        }
        Ok(())
    }

    /// Marks members who have had [`CONNECT_GRACE`] to connect but are not in
    /// the call's RTC room as left. Returns whether anyone was.
    #[tracing::instrument(
        name = "call.drop_absent_members",
        err,
        skip(self, call),
        fields(call_id = %call.id, checked = tracing::field::Empty, removed = tracing::field::Empty)
    )]
    pub(super) async fn drop_absent_members(
        &self,
        call: &Call,
        now: DateTime<Utc>,
    ) -> Result<bool, CallError> {
        let waited = |joined_at: DateTime<Utc>| now - joined_at >= CONNECT_GRACE;
        let participants: Vec<_> = self
            .repo
            .get_participants(&call.id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .into_iter()
            .filter(|participant| waited(participant.joined_at))
            .collect();
        let guests: Vec<_> = self
            .repo
            .get_active_guests(&call.id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .into_iter()
            .filter(|(_, joined_at)| waited(*joined_at))
            .collect();
        let checked = participants.len() + guests.len();
        tracing::Span::current().record("checked", checked);
        if checked == 0 {
            return Ok(false);
        }

        let connected: HashSet<String> = self
            .rtc_client
            .list_participant_identities(&call.room_name)
            .await
            .map_err(CallError::Internal)?
            // A room that no longer exists has no one in it.
            .unwrap_or_default()
            .into_iter()
            .collect();
        let connected_guests: HashSet<GuestId> = connected
            .iter()
            .filter_map(|identity| GuestId::parse_rtc_identity(identity))
            .collect();

        let mut removed = 0_usize;
        for participant in participants {
            if connected.contains(&participant.user_id) {
                continue;
            }
            let user_id = MacroUserIdStr::parse_from_str(&participant.user_id)
                .map_err(|e| CallError::Internal(e.into()))?;
            tracing::info!("marking disconnected participant as left");
            self.repo
                .remove_participant(&call.id, user_id)
                .await
                .map_err(|e| CallError::Internal(e.into()))?;
            removed += 1;
        }
        for (guest_id, _) in guests {
            if connected_guests.contains(&guest_id) {
                continue;
            }
            tracing::info!(%guest_id, "marking disconnected guest as left");
            self.repo.reconcile_guest(&call.id, guest_id, false).await?;
            removed += 1;
        }
        tracing::Span::current().record("removed", removed);
        Ok(removed > 0)
    }
}
