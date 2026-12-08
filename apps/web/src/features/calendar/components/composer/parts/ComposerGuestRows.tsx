import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { UserIcon } from '@core/component/UserIcon';
import CheckIcon from '@icon/system/regular/check.svg';
import QuestionIcon from '@icon/system/regular/question-mark.svg';
import CloseIcon from '@icon/system/regular/x.svg';
import { usePeopleBusy } from '@queries/calendar/team-availability';
import { cn } from '@ui';
import { createMemo, For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  composerGuestAttendee,
  composerGuestKey,
  composerGuestName,
  hasComposerGuests,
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
/** One row per guest; guests are removed by unchecking them in the picker. */
export function ComposerGuestRows(props: {
  selected: SelectedEventEditorGuest[];
  /** The phone sheet's 44px rows at its text size. */
  sheet?: boolean;
}) {
  const model = useCalendarComposer();
  // The organizer is listed only once someone else is invited.
  const guests = createMemo(() => {
    if (!hasComposerGuests(props.selected, model.guests.organizer?.email))
      return [];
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
  const people = usePeopleBusy(
    () => composerAvailabilityRange(model.range, model.timeZone()),
    () => guests().map(composerGuestKey)
  );
  usePending('calendar.guest-availability', people.isLoading);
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
          return (
            <div
              role="listitem"
              class={cn(
                'flex items-center rounded-lg',
                props.sheet ? 'min-h-11 gap-3' : 'min-h-8 gap-2 px-1'
              )}
            >
              <span class="size-6 shrink-0">
                <UserIcon
                  id={composerGuestKey(guest)}
                  name={name()}
                  size="fill"
                  suppressClick
                  showTooltip={false}
                />
              </span>
              <span class={cn('min-w-0 truncate', !props.sheet && 'text-sm')}>
                {name()}
              </span>
              <BusyIndicator
                busy={people.busy(composerGuestKey(guest))}
                reserveSpace
              />
              <Show when={organizer()}>
                <span class="shrink-0 text-xs text-ink-extra-muted">
                  {t('calendar.organizer')}
                </span>
              </Show>
              <span class="min-w-4 flex-1" />
              <span class="grid size-6 shrink-0 place-items-center">
                <Show when={model.isEdit() && response()}>
                  <span
                    role="img"
                    aria-label={t(
                      RESPONSE_LABELS[response() ?? 'needs_action']
                    )}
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
              </span>
            </div>
          );
        }}
      </For>
    </div>
  );
}
