import { Show } from 'solid-js';
import { BookingLanguageSwitch } from '../components/booking-language-switch';
import {
  type BookingGuestDetails,
  BookingPicker,
} from '../components/booking-picker';
import { PublicBookingLayout } from '../components/public-booking-layout';
import { PublicBookingProfile } from '../components/public-booking-profile';
import { useBookingLanguage } from '../context/booking-language';
import type { BookingReceipt, PublicEvent, PublicProfile } from '../core/types';
import type { BookingSource } from '../primitives/booking-flow';

export function PublicBookingView(props: {
  profile: PublicProfile;
  event?: PublicEvent;
  source: BookingSource;
  guest?: BookingGuestDetails;
  onEvent: (slug: string) => void;
  onReceipt: (r: BookingReceipt) => void;
  /** Shown inside another Macro page, which already carries the Macro name. */
  embedded?: boolean;
}) {
  const language = useBookingLanguage();
  return (
    <main class="flex min-h-screen flex-col overflow-y-auto bg-panel">
      <PublicBookingLayout
        embedded={props.embedded}
        languageSwitch={
          <Show when={language.own()}>
            {(own) => (
              <BookingLanguageSwitch
                own={own()}
                value={language.shown()}
                onChange={language.choose}
              />
            )}
          </Show>
        }
      >
        <Show
          when={props.event}
          fallback={
            <PublicBookingProfile
              profile={props.profile}
              onEvent={props.onEvent}
            />
          }
        >
          {(event) => (
            <BookingPicker
              profile={props.profile}
              event={event()}
              source={props.source}
              guest={props.guest}
              onReceipt={props.onReceipt}
            />
          )}
        </Show>
      </PublicBookingLayout>
    </main>
  );
}
