import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { Popover } from '@kobalte/core/popover';
import { MenuLayer } from '@ui';
import { createSignal, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { createComposerGuestSelection } from '../../../primitives/create-composer-guest-additions';
import { closeMenuWithoutCreatingEvent } from '../../../utils/open-event-outside-press';
import { ComposerGuestPicker } from '../guests/ComposerGuestPicker';
import { ComposerGuestPermissions } from '../parts/ComposerGuestPermissions';
import { ComposerGuestRows } from '../parts/ComposerGuestRows';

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
                class="menu-surface z-action-menu min-w-[max(16rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)] p-1.5 outline-none"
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
                  organizerEmail={model.guests.organizer?.email}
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
      <ComposerGuestRows
        selected={model.guests.selected}
        canRemove={(guest) => !disabled() && selection.canRemove(guest)}
        remove={selection.remove}
      />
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
