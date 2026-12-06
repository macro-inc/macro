import { t } from '@app/lib/i18n';
import { EventGuestPicker } from '../../../components/composer/EventGuestsEditor';
import {
  initialGuestOptions,
  type SelectedEventEditorGuest,
} from '../../../components/composer/event-form-model';
import { PhoneMenuPage } from '../../../components/composer/phone-menu/PhoneMenuPage';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';

export function MobileComposerPeoplePage(props: {
  current: () => SelectedEventEditorGuest[];
  added: () => SelectedEventEditorGuest[];
  onAddedChange: (added: SelectedEventEditorGuest[]) => void;
}) {
  const model = useCalendarComposer();
  const menus = usePhoneComposerMenu();
  // The organizer is listed first in the rows and is never a pickable guest.
  const organizer = () => {
    const email = model.guests.organizer?.email;
    return email ? initialGuestOptions(email, model.guests.options()) : [];
  };
  return (
    <PhoneMenuPage title={t('mobile.people')}>
      <EventGuestPicker
        options={model.guests.options}
        selected={props.added()}
        excluded={[...props.current(), ...organizer()]}
        onChange={props.onAddedChange}
        onClose={menus.close}
        fillHeight
      />
    </PhoneMenuPage>
  );
}
