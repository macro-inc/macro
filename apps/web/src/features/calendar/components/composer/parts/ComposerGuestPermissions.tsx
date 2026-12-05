import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CheckIcon from '@icon/system/regular/check.svg';
import type { GuestPolicy } from '@service-storage/generated/schemas/guestPolicy';
import { Dropdown, MenuLayer } from '@ui';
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
        <Dropdown.Trigger
          variant="value"
          finish="flat"
          size="select"
          fullWidth
          disabled={props.disabled}
          aria-label={t('calendar.guestPermissions')}
          aria-describedby={props.disabledReason ? id : undefined}
        >
          <span class="min-w-0 flex-1 truncate text-left">
            {selected() || t('calendar.guestPermissions')}
          </span>
          <CaretDownIcon class="size-3.5" />
        </Dropdown.Trigger>
        <MenuLayer>
          <Dropdown.Content
            portalScope="local"
            class="min-w-[max(16rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)]"
            onPointerDownOutside={closeMenuWithoutCreatingEvent}
          >
            <Dropdown.Group>
              <For each={GUEST_PERMISSIONS}>
                {(permission) => (
                  <Dropdown.CheckboxItem
                    closeOnSelect={false}
                    class={props.value[permission.key] ? 'bg-ink/6' : undefined}
                    indicator={
                      <span class="size-4 shrink-0">
                        <Show when={props.value[permission.key]}>
                          <CheckIcon class="size-4 text-ink-muted" />
                        </Show>
                      </span>
                    }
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
                  </Dropdown.CheckboxItem>
                )}
              </For>
            </Dropdown.Group>
          </Dropdown.Content>
        </MenuLayer>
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
