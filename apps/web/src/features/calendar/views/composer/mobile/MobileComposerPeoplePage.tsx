import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { EventGuestPicker } from '../../../components/composer/EventGuestsEditor';
import {
  initialGuestOptions,
  type SelectedEventEditorGuest,
} from '../../../components/composer/event-form-model';
import { PhoneMenuPage } from '../../../components/composer/phone-menu/PhoneMenuPage';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';
import { organizerKeptGuests } from '../../../core/composer-guests';
import { createGuestBusyMarks } from '../../../primitives/create-guest-busy-marks';

export function MobileComposerPeoplePage(props: {
  current: () => SelectedEventEditorGuest[];
  added: () => SelectedEventEditorGuest[];
  onAddedChange: (added: SelectedEventEditorGuest[]) => void;
}) {
  const model = useCalendarComposer();
  const menus = usePhoneComposerMenu();
  const busyMarks = createGuestBusyMarks();
  // The organizer is listed first in the rows and is never a pickable guest.
  const organizer = () => {
    const email = model.guests.organizer?.email;
    return email ? initialGuestOptions(email, model.guests.options()) : [];
  };
  const pickable = () =>
    organizerKeptGuests(
      props.added(),
      model.guests.organizer?.email,
      props.onAddedChange
    );
  return (
    <PhoneMenuPage title={t('mobile.people')} flush>
      <EventGuestPicker
        options={model.guests.options}
        selected={pickable().pickable}
        excluded={[...props.current(), ...organizer()]}
        onChange={(picked) => {
          const interaction = beginInteraction(
            'calendar.composer.guests.select'
          );
          try {
            pickable().change(picked);
          } finally {
            interaction.end();
          }
        }}
        onClose={menus.close}
        fillHeight
        sheet
        busy={busyMarks.busy}
        onRowShown={busyMarks.show}
      />
    </PhoneMenuPage>
  );
}
