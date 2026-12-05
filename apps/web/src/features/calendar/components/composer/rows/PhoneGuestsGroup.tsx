import { t } from '@app/lib/i18n';
import { TraceFlow } from '@app/observability/flow';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import { UserIcon } from '@core/component/UserIcon';
import UsersIcon from '@icon/system/regular/users.svg';
import CloseIcon from '@icon/system/regular/x.svg';
import { Checkbox } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';
import { composerGuestName } from '../../../core/composer-guests';
import { createComposerGuestSelection } from '../../../primitives/create-composer-guest-additions';
import {
  createComposerGuestPermissions,
  GUEST_PERMISSIONS,
} from '../../../primitives/create-composer-guest-permissions';
import { MobileComposerPeoplePage } from '../../../views/composer/mobile/MobileComposerPeoplePage';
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
        <For each={model.guests.selected}>
          {(guest, index) => (
            <SheetRow
              icon={index() === 0 ? <UsersIcon class="size-4" /> : undefined}
            >
              <div
                class="calendar-composer-guest-row group/guest relative flex min-h-11 items-center gap-2 rounded-lg px-3 not-touch:hover:bg-ink/6 focus-within:bg-ink/6"
                data-removable={
                  !disabled() && selection.canRemove(guest) ? '' : undefined
                }
              >
                <span class="size-6 shrink-0">
                  <UserIcon
                    id={guest.id}
                    name={composerGuestName(guest)}
                    size="fill"
                    suppressClick
                    showTooltip={false}
                  />
                </span>
                <span class="calendar-composer-guest-name min-w-0 flex-1 truncate text-sm font-medium">
                  {composerGuestName(guest)}
                </span>
                <Show when={!disabled() && selection.canRemove(guest)}>
                  <button
                    type="button"
                    class="absolute inset-y-0 right-0 flex items-center rounded-r-lg px-2 opacity-0 not-touch:hover:opacity-100 focus:opacity-100 group-hover/guest:opacity-100 group-focus-within/guest:opacity-100 touch:opacity-100 keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
                    aria-label={t('calendar.removeGuest', {
                      name: composerGuestName(guest),
                    })}
                    onClick={() => selection.remove(guest)}
                  >
                    <CloseIcon class="size-4" />
                  </button>
                </Show>
              </div>
            </SheetRow>
          )}
        </For>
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
