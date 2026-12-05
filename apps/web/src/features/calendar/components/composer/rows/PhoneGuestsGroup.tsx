import { t } from '@app/lib/i18n';
import { TraceFlow } from '@app/observability/flow';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import UsersIcon from '@icon/system/regular/users.svg';
import { Checkbox } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';
import { createComposerGuestSelection } from '../../../primitives/create-composer-guest-additions';
import {
  createComposerGuestPermissions,
  GUEST_PERMISSIONS,
} from '../../../primitives/create-composer-guest-permissions';
import { MobileComposerPeoplePage } from '../../../views/composer/mobile/MobileComposerPeoplePage';
import { ComposerGuestRows } from '../parts/ComposerGuestRows';
import { PhoneMenuTrigger } from '../phone-menu/PhoneMenuTrigger';
import { ComposerSummary } from './ComposerSummary';

export function PhoneGuestsGroup() {
  const model = useCalendarComposer();
  const menus = usePhoneComposerMenu();
  const [open, setOpen] = createSignal(false);
  const { current, added, disabled, selection } = createComposerGuestSelection(
    model.guests
  );
  const permissions = createComposerGuestPermissions({
    value: () => model.guestPolicy.value,
    disabled: () => model.guestPolicy.disabled,
    onChange: model.guestPolicy.onChange,
  });
  let picker: HTMLDivElement | undefined;
  const reveal = () => {
    setOpen(true);
    queueMicrotask(() =>
      picker?.querySelector<HTMLButtonElement>('button')?.click()
    );
  };
  const selectedPermissions = () =>
    GUEST_PERMISSIONS.filter(
      (permission) => model.guestPolicy.value[permission.key]
    )
      .map((permission) => t(permission.label))
      .join(', ');
  return (
    <SheetGroup aria-label={t('mobile.people')}>
      <Show
        when={open()}
        fallback={
          <SheetRow icon={<UsersIcon class="size-4" />}>
            <ComposerSummary
              name="guests"
              title={
                model.guests.selected.length
                  ? t('calendar.guestCount', {
                      count: model.guests.selected.length,
                    })
                  : t('calendar.guestSummaryEmpty')
              }
              detail={
                model.guests.selected.length ? selectedPermissions() : undefined
              }
              empty={model.guests.selected.length === 0}
              onOpen={reveal}
            />
          </SheetRow>
        }
      >
        <Show when={!disabled()}>
          <div ref={picker}>
            <PhoneMenuTrigger
              menu="people"
              title={t('calendar.addGuests')}
              value={t('calendar.addGuests')}
              icon={<UsersIcon class="size-4" />}
              placeholder
            />
          </div>
          <Show when={menus.when.state.active === 'people'}>
            <TraceFlow name="calendar.composer.people">
              <MobileComposerPeoplePage
                current={current}
                added={added}
                onAddedChange={selection.replace}
              />
            </TraceFlow>
          </Show>
        </Show>
        <SheetRow icon={<UsersIcon class="size-4" />}>
          <ComposerGuestRows selected={model.guests.selected} />
        </SheetRow>
        <Show
          when={model.guests.selected.length > 0 && model.showsGuestPolicy()}
        >
          <SheetRow>
            <span class="px-3 text-xs text-ink-extra-muted">
              {t('calendar.guestPermissions')}
            </span>
          </SheetRow>
          <For each={GUEST_PERMISSIONS}>
            {(permission) => (
              <SheetRow>
                <Checkbox
                  size="lg"
                  class="min-h-11 w-full flex-row-reverse justify-between px-3"
                  checked={model.guestPolicy.value[permission.key]}
                  disabled={permissions.isDisabled(permission.key)}
                  onChange={(checked) =>
                    permissions.change(permission.key, checked)
                  }
                >
                  <Checkbox.Control class="text-ink-muted data-checked:border-edge-muted data-checked:bg-ink/6 peer-focus-visible:outline-edge-muted" />
                  <Checkbox.Label>{t(permission.label)}</Checkbox.Label>
                </Checkbox>
              </SheetRow>
            )}
          </For>
        </Show>
        <Show when={model.guests.guestListHidden}>
          <p class="px-3 pb-2 text-xs text-ink-muted">
            {t('calendar.guestListHidden')}
          </p>
        </Show>
        <Show when={model.guests.readOnlyReason}>
          {(reason) => (
            <p class="px-3 pb-2 text-xs text-ink-muted">{reason()}</p>
          )}
        </Show>
      </Show>
    </SheetGroup>
  );
}
