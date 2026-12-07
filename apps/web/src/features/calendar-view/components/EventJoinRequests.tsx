import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { OwnerLabel } from '@entity/owner/owner-display';
import UserPlusIcon from '@icon/system/regular/user-plus.svg';
import {
  type CalendarJoinRequest,
  isAlreadyAnswered,
  useCalendarJoinRequestsQuery,
  useRespondToCalendarJoinRequestMutation,
} from '@queries/calendar/join-requests';
import { isGuestInviteRefused } from '@queries/calendar/mutations';
import { queryReadyGate } from '@queries/gate';
import type { CalendarJoinRequestDecision } from '@service-calendar/generated/schemas/calendarJoinRequestDecision';
import { Button } from '@ui';
import { For, Show } from 'solid-js';

/**
 * Channel members who asked to be added to this event after it was shared
 * with their channel. Adding one invites them through the provider, which is
 * why only someone who can change the event sees the requests.
 */
export function EventJoinRequests(props: {
  eventId: string;
  canModify: boolean;
}) {
  const requests = useCalendarJoinRequestsQuery(
    () => props.eventId,
    () => ({ enabled: props.canModify })
  );
  // Reading `data` while pending would suspend the details panel.
  const pending = () => (queryReadyGate(requests) ? requests.data : []);

  const respond = useRespondToCalendarJoinRequestMutation({
    onSuccess: (request, { decision }) => {
      if (isAlreadyAnswered(request, decision)) {
        toast.alert(
          request.status === 'accepted'
            ? t('calendar.joinRequestAlreadyInvited', {
                email: request.requesterEmail,
              })
            : t('calendar.joinRequestAlreadyDeclined')
        );
        return;
      }
      toast.success(
        request.status === 'accepted'
          ? t('calendar.joinRequestInvited', { email: request.requesterEmail })
          : t('calendar.joinRequestDeclined')
      );
    },
    onError: (error) =>
      toast.failure(
        isGuestInviteRefused(error)
          ? t('calendar.joinRequestRestricted')
          : t('calendar.joinRequestFailed')
      ),
  });
  const answer = (
    request: CalendarJoinRequest,
    decision: CalendarJoinRequestDecision
  ) => respond.mutate({ request, decision });

  return (
    <Show when={props.canModify && pending().length > 0}>
      <section
        aria-label={t('calendar.joinRequests')}
        class="border-edge-muted mx-3 mb-3 grid grid-cols-[1.25rem_minmax(0,1fr)] gap-x-4 rounded-lg border bg-active p-3 text-sm text-ink-muted sm:mt-2 sm:grid-cols-[1rem_minmax(0,1fr)] sm:gap-x-3 sm:text-xs"
      >
        <span
          aria-hidden="true"
          class="flex size-5 shrink-0 items-center justify-center rounded bg-control text-ink-muted sm:size-4"
        >
          <UserPlusIcon class="size-3" />
        </span>
        <div class="flex min-w-0 flex-col gap-3">
          <div role="status" class="font-medium text-ink">
            {pending().length === 1
              ? t('calendar.joinRequestOne')
              : t('calendar.joinRequestMany', { count: pending().length })}
          </div>
          <For each={pending()}>
            {(request) => (
              <div class="flex min-w-0 flex-wrap items-center justify-between gap-2">
                <div class="min-w-0">
                  <OwnerLabel ownerId={request.requesterId} />
                  <p class="truncate text-xs text-ink-muted">
                    {request.requesterEmail}
                  </p>
                </div>
                <div class="flex shrink-0 gap-1">
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={respond.isPending}
                    onClick={() => answer(request, 'decline')}
                  >
                    {t('calendar.declineJoinRequest')}
                  </Button>
                  <Button
                    variant="primary"
                    size="sm"
                    disabled={respond.isPending}
                    onClick={() => answer(request, 'accept')}
                  >
                    {t('calendar.addAsGuest')}
                  </Button>
                </div>
              </div>
            )}
          </For>
        </div>
      </section>
    </Show>
  );
}
