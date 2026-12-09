//! Answering a calendar invitation as an owned or linked inbox.
use super::*;

impl<R, G, T, B, N> CalendarMutationServiceImpl<R, G, T, B, N>
where
    R: CalendarRepository,
    G: CalendarMutationProvider,
    T: CalendarAccessTokenProvider,
    B: MacroEventBroker,
    N: CalendarRefreshNotifier,
{
    pub(super) async fn rsvp_to_event(
        &self,
        requester_id: &str,
        event_id: Uuid,
        calendar_id: Option<Uuid>,
        response: AttendeeResponseStatus,
        scope: CalendarRsvpScope,
        responding_email: Option<String>,
    ) -> Result<CalendarEvent, CalendarMutationError> {
        let target = self
            .resolve_mutation_target(requester_id, event_id, calendar_id)
            .await?;
        tracing::Span::current().record("calendar_id", tracing::field::display(target.calendar_id));
        if target.is_read_only {
            return Err(CalendarMutationError::ReadOnly);
        }
        // The owner is listed on a snapshot only so the provider accepts it;
        // their answer would never reach the meeting.
        if target.is_snapshot {
            return Err(CalendarMutationError::Snapshot);
        }
        self.require_provider_writes(target.token_identity.provider)?;
        let Some(actor) = target.actor.as_ref() else {
            return Err(CalendarMutationError::NotAttendee);
        };
        // Without an address, answer as the copy's inbox (owned or linked), as
        // the web does by sending the copy's `is_self` row. When the copy's
        // inbox is not in the acting set, fall back only to the requester's
        // directly owned inboxes so a linked inbox never answers an unrelated
        // copy.
        let selected_actor = match responding_email.as_deref() {
            Some(email) => actor
                .select(email)
                .ok_or(CalendarMutationError::NotAttendee)?,
            None => actor
                .through(target.email_link_id)
                .or_else(|| actor.owned())
                .ok_or(CalendarMutationError::NotAttendee)?,
        };
        if let Some(inbox) = selected_actor.primary_for(target.email_link_id) {
            let span = tracing::Span::current();
            span.record("responding_link_id", tracing::field::display(inbox.link_id));
            span.record("responding_inbox", inbox.ownership.as_str());
        }
        let access_token = self.fetch_token(&target.token_identity).await?;
        let outcome = self
            .provider
            .rsvp_event(
                &access_token,
                &target.provider_target(OccurrenceRange::maintenance_horizon(Utc::now())),
                target.master_provider_event_id(),
                target.stand_in_provider_event_id(),
                &selected_actor,
                response,
                &scope,
            )
            .await
            .map_err(provider_error)?;
        match outcome {
            ProviderRsvpOutcome::Applied(upsert) => match &scope {
                CalendarRsvpScope::All => self.persist_echo(target.actor.as_ref(), *upsert).await,
                CalendarRsvpScope::ThisEvent { recurrence_id } => {
                    self.persist_occurrence_echo(target.actor.as_ref(), *upsert, recurrence_id)
                        .await
                }
            },
            ProviderRsvpOutcome::RespondedAndRemoved(mut event) => {
                self.retire_gone_source(&target).await;
                event.id = target.event_id;
                if let Some(actor) = &target.actor {
                    actor.mark_event(&mut event, target.email_link_id);
                }
                Ok(*event)
            }
            ProviderRsvpOutcome::NotAttendee => Err(CalendarMutationError::NotAttendee),
            ProviderRsvpOutcome::Gone => {
                self.retire_gone_source(&target).await;
                Err(CalendarMutationError::NotFound)
            }
        }
    }
}

/// The span outcome of an RSVP.
pub(super) fn rsvp_outcome(result: &Result<CalendarEvent, CalendarMutationError>) -> &'static str {
    match result {
        Ok(_) => "applied",
        Err(CalendarMutationError::NotAttendee) => "not_attendee",
        Err(CalendarMutationError::ReadOnly) => "read_only",
        Err(CalendarMutationError::Snapshot) => "snapshot",
        Err(CalendarMutationError::NotFound | CalendarMutationError::OccurrenceNotFound) => {
            "not_found"
        }
        Err(CalendarMutationError::ReauthRequired(_)) => "reauth_required",
        Err(_) => "failed",
    }
}
