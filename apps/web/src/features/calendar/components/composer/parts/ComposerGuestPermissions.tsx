import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import type { GuestPolicy } from '@service-storage/generated/schemas/guestPolicy';
import { Dropdown } from '@ui';
import { createUniqueId, For, Show } from 'solid-js';
import {
  createComposerGuestPermissions,
  GUEST_PERMISSIONS,
} from '../../../primitives/create-composer-guest-permissions';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';

export interface ComposerGuestPermissionsProps {
  value: GuestPolicy;
  onChange: (value: GuestPolicy) => void;
  disabled?: boolean;
  disabledReason?: string;
}

export function ComposerGuestPermissions(props: ComposerGuestPermissionsProps) {
  const id = createUniqueId();
  const permissions = createComposerGuestPermissions({
    value: () => props.value,
    disabled: () => props.disabled ?? false,
    onChange: (value) => props.onChange(value),
  });
  return (
    <div class="flex min-w-0 flex-col gap-1">
      <Dropdown placement="bottom-start">
        <Dropdown.Trigger
          variant="value"
          finish="flat"
          size="select"
          fullWidth
          disabled={props.disabled}
          aria-label={t('calendar.guestPermissions')}
          aria-describedby={props.disabledReason ? id : undefined}
        >
          <span class="min-w-0 flex-1 text-left">
            {t('calendar.guestPermissions')}
          </span>
          <CaretDownIcon class="size-3.5" />
        </Dropdown.Trigger>
        <Dropdown.Content
          portalScope="local"
          class="min-w-64 max-w-[calc(100vw-2rem)]"
          onPointerDownOutside={closeMenuWithoutCreatingEvent}
        >
          <Dropdown.Group>
            <For each={GUEST_PERMISSIONS}>
              {(permission) => (
                <Dropdown.CheckboxItem
                  closeOnSelect={false}
                  checked={props.value[permission.key]}
                  disabled={permissions.isDisabled(permission.key)}
                  onChange={(checked) =>
                    permissions.change(permission.key, checked)
                  }
                >
                  {t(permission.label)}
                </Dropdown.CheckboxItem>
              )}
            </For>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
      <Show when={props.disabledReason}>
        {(reason) => (
          <p id={id} class="text-xs text-ink-muted">
            {reason()}
          </p>
        )}
      </Show>
    </div>
  );
}
