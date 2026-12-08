import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import UserGearIcon from '@icon/system/regular/user-gear.svg';
import type { GuestPolicy } from '@service-storage/generated/schemas/guestPolicy';
import { Dropdown } from '@ui';
import { createUniqueId, For, Show } from 'solid-js';
import {
  createComposerGuestPermissions,
  GUEST_PERMISSIONS,
} from '../../../primitives/create-composer-guest-permissions';
import {
  ComposerCheckboxItem,
  ComposerMenuContent,
  ComposerMenuTrigger,
} from './ComposerMenu';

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
    onChange: props.onChange,
  });
  const selected = () =>
    GUEST_PERMISSIONS.filter((permission) => props.value[permission.key])
      .map((permission) => t(permission.label))
      .join(', ');
  return (
    <div class="flex min-w-0 flex-col gap-1">
      <Dropdown
        placement="bottom-start"
        onOpenChange={(open) => {
          if (open)
            beginInteraction('calendar.composer.permissions.open').end();
        }}
      >
        <ComposerMenuTrigger
          label={t('calendar.guestPermissions')}
          disabled={props.disabled}
          field
          describedBy={props.disabledReason ? id : undefined}
          leading={<UserGearIcon class="size-4 shrink-0 text-ink-muted" />}
        >
          {selected() || t('calendar.guestPermissions')}
        </ComposerMenuTrigger>
        <ComposerMenuContent>
          <For each={GUEST_PERMISSIONS}>
            {(permission) => (
              <ComposerCheckboxItem
                closeOnSelect={false}
                checked={props.value[permission.key]}
                disabled={permissions.isDisabled(permission.key)}
                onChange={(checked) => {
                  const interaction = beginInteraction(
                    'calendar.composer.permissions.change'
                  );
                  try {
                    permissions.change(permission.key, checked);
                  } finally {
                    interaction.end();
                  }
                }}
              >
                {t(permission.label)}
              </ComposerCheckboxItem>
            )}
          </For>
        </ComposerMenuContent>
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
