import {
  type BookingGuestDetails,
  BookingPicker,
} from '@app/features/scheduling/components/booking-picker';
import { usePending } from '@app/observability/flow';
import Check from '@icon/system/regular/check-circle.svg';
import Eye from '@icon/system/regular/eye.svg';
import { Skeleton } from '@ui/components/Skeleton';
import { Match, Show, Switch } from 'solid-js';
import { SectionHeading } from '../components/respond/respond-screens';
import { useFormContext } from '../context/form-context';
import type { UnlockedBooking } from '../core/form-model';

/**
 * The booking step: the native booking picker for the event the server
 * unlocked, or in preview the editor's own event, which shows real times
 * but never books.
 */
export function BookingStepView(props: {
  booking: Pick<UnlockedBooking, 'title' | 'description' | 'target'>;
  preview: boolean;
  guest?: BookingGuestDetails;
}) {
  const context = useFormContext();
  const event = context.booking.createEvent(() => props.booking.target);
  usePending(
    'form.booking.event',
    () => event.value() === undefined && !event.failure()
  );
  const source = context.booking.createSource();
  return (
    <section
      class="flex flex-col gap-3"
      aria-label={props.booking.title || 'Book a time'}
    >
      <Show
        when={props.preview}
        fallback={
          <p
            role="status"
            class="flex items-center gap-2 rounded-lg border border-edge-muted bg-panel px-3 py-2 text-sm text-ink"
          >
            <Check class="size-4 shrink-0 text-success" aria-hidden="true" />
            {props.guest
              ? 'Your request is saved. Pick a time or we’ll follow up.'
              : 'Your response is saved. Choose a time to finish.'}
          </p>
        }
      >
        <p class="flex items-center gap-2 rounded-lg border border-edge-muted bg-panel px-3 py-2 text-sm text-ink-muted">
          <Eye class="size-4 shrink-0" aria-hidden="true" />
          Preview: browse the real availability. Nothing is booked.
        </p>
      </Show>
      <Show when={!props.guest}>
        <SectionHeading
          title={props.booking.title || 'Book a time'}
          description={props.booking.description}
        />
      </Show>
      <Switch
        fallback={
          <Skeleton.Root label="Loading the calendar">
            <Skeleton.Box radius="xl" class="h-80 w-full rounded-2xl" />
          </Skeleton.Root>
        }
      >
        <Match when={event.failure()}>
          <p
            role="alert"
            class="rounded-xl border border-edge bg-surface px-4 py-3 text-sm text-ink"
          >
            {props.guest
              ? 'The calendar couldn’t be loaded. We’ll follow up by email.'
              : 'The calendar couldn’t be loaded. Reload the page to try again.'}
          </p>
        </Match>
        <Match when={event.value() === null}>
          <p
            role="alert"
            class="rounded-xl border border-edge bg-surface px-4 py-3 text-sm text-ink"
          >
            This booking link is no longer available. The form’s owner can share
            another way to book.
          </p>
        </Match>
        <Match when={event.value()}>
          {(read) => (
            // Keyed on the profile: the picker captures it once, and a
            // refetched copy of the same event must not remount a booking
            // in flight.
            <Show when={read().profile.id} keyed>
              <BookingPicker
                profile={read().profile}
                event={read().event}
                source={source}
                guest={props.guest}
                preview={props.preview}
                onReceipt={context.booking.openReceipt}
              />
            </Show>
          )}
        </Match>
      </Switch>
    </section>
  );
}
