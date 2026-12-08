import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { EditorPopover } from '@property/editors/popover/EditorPopover';
import { Dropdown, MenuLayer } from '@ui';
import { createSignal, onCleanup, onMount, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  hasComposerGuests,
  organizerKeptGuests,
} from '../../../core/composer-guests';
import { createComposerGuestSelection } from '../../../primitives/create-composer-guest-additions';
import { createGuestBusyMarks } from '../../../primitives/create-guest-busy-marks';
import { EventGuestPicker } from '../EventGuestsEditor';
import { initialGuestOptions } from '../event-form-model';
import { composerSelectTriggerClasses } from '../parts/ComposerFieldRow';
import { ComposerGuestPermissions } from '../parts/ComposerGuestPermissions';
import { ComposerGuestRows } from '../parts/ComposerGuestRows';

/**
 * The open guests group: the search field (its picker opens with the group),
 * one row per guest, then guest permissions.
 */
export function ComposerGuestsGroup(
  props: {
    pickerOpen?: boolean;
    /**
     * The picker closed with no one invited: the group goes back to rest.
     * `restoreFocus` is false when a press outside closed it, so focus stays
     * where that press put it.
     */
    onEmptyClose?: (restoreFocus: boolean) => void;
  } = {}
) {
  const model = useCalendarComposer();
  const { current, added, disabled, selection } = createComposerGuestSelection(
    model.guests
  );
  const [open, setOpen] = createSignal(props.pickerOpen ?? true);
  let trigger: HTMLButtonElement | undefined;
  let root: HTMLDivElement | undefined;
  // Escape, Close and outside presses all close the picker; only a keyboard
  // close hands focus back, so an outside press keeps the field it hit.
  let pressedOutside = false;
  onMount(() => {
    const pointerDown = (event: PointerEvent) => {
      const target = event.target;
      pressedOutside =
        target instanceof Element &&
        !root?.contains(target) &&
        !target.closest('[role="menu"]');
    };
    document.addEventListener('pointerdown', pointerDown, true);
    onCleanup(() =>
      document.removeEventListener('pointerdown', pointerDown, true)
    );
  });
  // The organizer is listed first in the rows and is never a pickable guest.
  const fixed = () => {
    const email = model.guests.organizer?.email;
    const organizer = email
      ? initialGuestOptions(email, model.guests.options())
      : [];
    return [...current(), ...organizer];
  };
  const pickable = () =>
    organizerKeptGuests(
      added(),
      model.guests.organizer?.email,
      selection.replace
    );
  const busyMarks = createGuestBusyMarks();
  const closed = () => {
    setOpen(false);
    const restoreFocus = !pressedOutside;
    if (hasComposerGuests(model.guests.selected, model.guests.organizer?.email))
      return restoreFocus;
    props.onEmptyClose?.(restoreFocus);
    return props.onEmptyClose === undefined && restoreFocus;
  };
  const close = () => {
    if (closed()) trigger?.focus({ preventScroll: true });
  };
  return (
    <div ref={root} class="flex min-w-0 flex-col gap-2">
      <Show when={!disabled()}>
        <Dropdown
          open={open()}
          onOpenChange={(next) => {
            if (next) {
              beginInteraction('calendar.composer.guests.search').end();
              pressedOutside = false;
              setOpen(true);
            } else closed();
          }}
          placement="bottom-start"
        >
          <Dropdown.Trigger
            ref={trigger}
            variant="value"
            finish="flat"
            size="md"
            class={composerSelectTriggerClasses(
              'h-9 focus-visible:outline-none keyboard:focus-visible:ring-0 keyboard:popup-open:ring-0 not-touch:not-data-disabled:hover:bg-control not-touch:not-data-disabled:hover:overlay-button-tertiary-hover keyboard:focus-visible:overlay-button-tertiary-hover'
            )}
            fullWidth
          >
            <span class="min-w-0 flex-1 truncate text-left text-ink-extra-muted">
              {t('calendar.addGuests')}
            </span>
          </Dropdown.Trigger>
          {/* EditorPopover holds a window Escape listener while mounted, so it
            mounts only while the picker is open. */}
          <Show when={open()}>
            <MenuLayer>
              <EditorPopover
                portalScope="local"
                class="w-(--kb-popper-anchor-width) max-w-[calc(100vw-2rem)]"
                onClose={close}
              >
                <EventGuestPicker
                  options={model.guests.options}
                  selected={pickable().pickable}
                  excluded={fixed()}
                  onChange={(picked) => {
                    const interaction = beginInteraction(
                      'calendar.composer.guests.select'
                    );
                    try {
                      pickable().change(picked);
                    } finally {
                      interaction.end();
                    }
                  }}
                  onClose={close}
                  busy={busyMarks.busy}
                  onRowShown={busyMarks.show}
                />
              </EditorPopover>
            </MenuLayer>
          </Show>
        </Dropdown>
      </Show>
      <ComposerGuestRows selected={model.guests.selected} />
      <Show
        when={
          hasComposerGuests(
            model.guests.selected,
            model.guests.organizer?.email
          ) && model.showsGuestPolicy()
        }
      >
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
