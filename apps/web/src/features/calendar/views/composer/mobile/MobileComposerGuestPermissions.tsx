import { t } from '@app/lib/i18n';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import ShieldIcon from '@icon/system/regular/shield-check.svg';
import { For } from 'solid-js';
import { PhoneMenu } from '../../../components/composer/phone-menu/PhoneMenu';
import { PhoneMenuChoice } from '../../../components/composer/phone-menu/PhoneMenuChoice';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  createComposerGuestPermissions,
  GUEST_PERMISSIONS,
} from '../../../primitives/create-composer-guest-permissions';

export function MobileComposerGuestPermissions() {
  const model = useCalendarComposer();
  const permissions = createComposerGuestPermissions({
    value: () => model.guestPolicy.value,
    disabled: () => model.guestPolicy.disabled,
    onChange: model.guestPolicy.onChange,
  });
  return (
    <SheetGroup aria-label={t('calendar.guestPermissions')}>
      <PhoneMenu
        menu="guest-permissions"
        title={t('calendar.guestPermissions')}
        value={t('calendar.guestPermissions')}
        icon={<ShieldIcon class="size-4" />}
        disabled={model.guestPolicy.disabled}
      >
        <For each={GUEST_PERMISSIONS}>
          {(permission) => (
            <PhoneMenuChoice
              label={t(permission.label)}
              selected={model.guestPolicy.value[permission.key]}
              disabled={permissions.isDisabled(permission.key)}
              onChoose={() =>
                permissions.change(
                  permission.key,
                  !model.guestPolicy.value[permission.key]
                )
              }
            />
          )}
        </For>
      </PhoneMenu>
    </SheetGroup>
  );
}
