import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { UserIcon } from '@core/component/UserIcon';
import CloseIcon from '@icon/system/regular/x.svg';
import { Popover } from '@kobalte/core/popover';
import { MenuLayer } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { composerGuestName } from '../../../core/composer-guests';
import { createComposerGuestSelection } from '../../../primitives/create-composer-guest-additions';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { ComposerGuestPicker } from '../guests/ComposerGuestPicker';
import { ComposerGuestPermissions } from '../parts/ComposerGuestPermissions';

export function ComposerGuestsGroup() {
  const model = useCalendarComposer();
  const { current, added, disabled, selection } = createComposerGuestSelection(
    model.guests
  );
  let trigger: HTMLButtonElement | undefined;
  let menu: HTMLDivElement | undefined;
  const [open, setOpen] = createSignal(true);
  return (
    <div class="flex min-w-0 flex-col gap-2">
      <Show when={!disabled()}>
        <Popover
          open={open()}
          onOpenChange={setOpen}
          placement="bottom-start"
          gutter={4}
        >
          <Popover.Trigger
            ref={trigger}
            class="h-8 w-full rounded-lg px-3 text-left text-sm text-ink-extra-muted not-touch:hover:bg-ink/6 keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
            onClick={() => {
              const interaction = beginInteraction(
                'calendar.composer.guests.search'
              );
              interaction.end();
            }}
          >
            {t('calendar.addGuests')}
          </Popover.Trigger>
          <ScopedPortal scope="local">
            <MenuLayer>
              <Popover.Content
                ref={menu}
                class="menu-surface z-action-menu w-[var(--kb-popper-anchor-width)] min-w-64 max-w-[calc(100vw-2rem)] p-1.5 outline-none"
                onPointerDownOutside={closeMenuWithoutCreatingEvent}
                onOpenAutoFocus={() => {
                  queueMicrotask(() =>
                    menu
                      ?.querySelector<HTMLInputElement>('input')
                      ?.focus({ preventScroll: true })
                  );
                }}
              >
                <Popover.Title class="sr-only">
                  {t('calendar.guests')}
                </Popover.Title>
                <ComposerGuestPicker
                  options={model.guests.options}
                  selected={added()}
                  excluded={current()}
                  onChange={selection.replace}
                  onClose={() => {
                    setOpen(false);
                    trigger?.focus();
                  }}
                />
              </Popover.Content>
            </MenuLayer>
          </ScopedPortal>
        </Popover>
      </Show>
      <For each={model.guests.selected}>
        {(guest) => (
          <div
            class="calendar-composer-guest-row group/guest relative flex min-h-8 items-center gap-2 rounded-lg px-1 not-touch:hover:bg-ink/6 focus-within:bg-ink/6"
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
                class="absolute inset-y-0 right-0 flex items-center rounded-r-lg px-2 opacity-0 transition-opacity not-touch:hover:opacity-100 focus:opacity-100 group-hover/guest:opacity-100 group-focus-within/guest:opacity-100 touch:opacity-100 keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
                aria-label={t('calendar.removeGuest', {
                  name: composerGuestName(guest),
                })}
                onClick={() => {
                  const interaction = beginInteraction(
                    'calendar.composer.guest.remove'
                  );
                  try {
                    selection.remove(guest);
                  } finally {
                    interaction.end();
                  }
                }}
              >
                <CloseIcon class="size-4" />
              </button>
            </Show>
          </div>
        )}
      </For>
      <Show when={model.guests.selected.length > 0 && model.showsGuestPolicy()}>
        <ComposerGuestPermissions {...model.guestPolicy} />
      </Show>
      <Show when={model.guests.guestListHidden}>
        <p class="text-xs text-ink-muted">{t('calendar.guestListHidden')}</p>
      </Show>
      <Show when={model.guests.readOnlyReason}>
        {(reason) => <p class="text-xs text-ink-muted">{reason()}</p>}
      </Show>
    </div>
  );
}
