import { t } from '@app/lib/i18n';
import type { SelectedEventEditorGuest } from '../../../components/composer/event-form-model';
import { ComposerGuestPicker } from '../../../components/composer/guests/ComposerGuestPicker';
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
  return (
    <PhoneMenuPage title={t('mobile.people')}>
      <ComposerGuestPicker
        options={model.guests.options}
        selected={props.added()}
        excluded={props.current()}
        organizerEmail={model.guests.organizer?.email}
        onChange={props.onAddedChange}
        onClose={menus.close}
        fillHeight
      />
    </PhoneMenuPage>
  );
}
