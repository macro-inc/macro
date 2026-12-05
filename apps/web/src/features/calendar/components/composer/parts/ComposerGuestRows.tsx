import { t } from '@app/lib/i18n';
import { beginInteraction, usePending } from '@app/observability/flow';
import { UserIcon } from '@core/component/UserIcon';
import CheckIcon from '@icon/system/regular/check.svg';
import QuestionIcon from '@icon/system/regular/question-mark.svg';
import CloseIcon from '@icon/system/regular/x.svg';
import { useTeamAvailabilityQuery } from '@queries/calendar/team-availability';
import { createMemo, For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  composerGuestAttendee,
  composerGuestKey,
  composerGuestName,
  orderedComposerGuests,
} from '../../../core/composer-guests';
import { composerAvailabilityRange } from '../../../primitives/composer-availability-range';
import { BusyIndicator } from '../../BusyIndicator';
import {
  initialGuestOptions,
  type SelectedEventEditorGuest,
} from '../event-form-model';

const RESPONSE_LABELS = {
  accepted: 'calendar.attendeeAccepted',
  declined: 'calendar.attendeeDeclined',
  tentative: 'calendar.attendeeTentative',
  needs_action: 'calendar.attendeeNeedsAction',
} as const;
export function ComposerGuestRows(props: {
  selected: SelectedEventEditorGuest[];
  canRemove?: (guest: SelectedEventEditorGuest) => boolean;
  remove?: (guest: SelectedEventEditorGuest) => void;
}) {
  const model = useCalendarComposer();
  const guests = createMemo(() => {
    const ordered = orderedComposerGuests(
      props.selected,
      model.guests.organizer?.email
    );
    const organizer = model.guests.organizer;
    if (
      !organizer ||
      ordered.some(
        (guest) =>
          composerGuestKey(guest) === `macro|${organizer.email.toLowerCase()}`
      )
    )
      return ordered;
    return [
      ...initialGuestOptions(organizer.email, model.guests.options()),
      ...ordered,
    ];
  });
  const availability = useTeamAvailabilityQuery(
    () => composerAvailabilityRange(model.range, model.timeZone()),
    () => guests().map(composerGuestKey)
  );
  usePending('calendar.guest-availability', () => availability.isLoading);
  const busyIds = createMemo(
    () =>
      new Set(
        availability.isSuccess
          ? availability.data.members
              .filter((member) => member.busy.length > 0)
              .map((member) => member.userId)
          : []
      )
  );
  return (
    <div role="list" aria-label={t('calendar.guests')}>
      <For each={guests()}>
        {(guest) => {
          const organizer = () =>
            model.guests.organizer?.email.toLowerCase() ===
            guest.data.email.toLowerCase();
          const attendee = () =>
            composerGuestAttendee(guest, model.guests.attendees);
          const name = () => {
            const saved =
              attendee()?.displayName ||
              (organizer() ? model.guests.organizer?.name : undefined);
            return saved || composerGuestName(guest);
          };
          const response = () => attendee()?.responseStatus;
          const removable = () =>
            !organizer() &&
            props.canRemove?.(guest) === true &&
            props.remove !== undefined;
          return (
            <div
              role="listitem"
              class="calendar-composer-guest-row group/guest relative flex min-h-8 items-center gap-2 rounded-lg px-1 not-touch:hover:bg-ink/6 focus-within:bg-ink/6"
              data-removable={removable() ? '' : undefined}
            >
              <span class="size-6 shrink-0 rounded-full bg-ink/6">
                <UserIcon
                  id={composerGuestKey(guest)}
                  name={name()}
                  size="fill"
                  class="bg-ink/6 text-ink"
                  suppressClick
                  showTooltip={false}
                />
              </span>
              <span class="calendar-composer-guest-name min-w-0 truncate text-sm">
                {name()}
              </span>
              <BusyIndicator busy={busyIds().has(composerGuestKey(guest))} />
              <Show when={organizer()}>
                <span class="shrink-0 text-xs text-ink-extra-muted">
                  {t('calendar.organizer')}
                </span>
              </Show>
              <span class="min-w-8 flex-1" />
              <Show when={model.isEdit() && response()}>
                <span
                  role="img"
                  aria-label={t(RESPONSE_LABELS[response() ?? 'needs_action'])}
                  class="shrink-0 px-2"
                  classList={{
                    'not-touch:group-hover/guest:opacity-0 group-focus-within/guest:opacity-0':
                      removable(),
                  }}
                >
                  <Show when={response() === 'accepted'}>
                    <CheckIcon class="size-3.5 text-success" />
                  </Show>
                  <Show when={response() === 'declined'}>
                    <CloseIcon class="size-3.5 text-failure" />
                  </Show>
                  <Show when={response() === 'tentative'}>
                    <QuestionIcon class="size-3.5 text-warning" />
                  </Show>
                  <Show when={response() === 'needs_action'}>
                    <QuestionIcon class="size-3.5 text-ink-muted" />
                  </Show>
                </span>
              </Show>
              <Show when={removable()}>
                <button
                  type="button"
                  class="absolute inset-y-0 right-0 flex items-center rounded-r-lg bg-(--composer-title-surface,var(--color-menu)) px-2 opacity-0 not-touch:group-hover/guest:opacity-100 focus:opacity-100 group-focus-within/guest:opacity-100 keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
                  aria-label={t('calendar.removeGuest', { name: name() })}
                  onClick={() => {
                    const interaction = beginInteraction(
                      'calendar.composer.guest.remove'
                    );
                    try {
                      props.remove?.(guest);
                    } finally {
                      interaction.end();
                    }
                  }}
                >
                  <CloseIcon class="size-4" />
                </button>
              </Show>
            </div>
          );
        }}
      </For>
    </div>
  );
}
