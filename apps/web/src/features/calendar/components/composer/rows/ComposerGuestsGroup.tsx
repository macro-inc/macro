import { t } from '@app/lib/i18n';
import { beginInteraction, usePending } from '@app/observability/flow';
import { EditorPopover } from '@property/editors/popover/EditorPopover';
import { useTeamAvailabilityQuery } from '@queries/calendar/team-availability';
import { Dropdown, MenuLayer } from '@ui';
import { createMemo, createSignal, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  composerGuestKey,
  organizerKeptGuests,
} from '../../../core/composer-guests';
import { composerAvailabilityRange } from '../../../primitives/composer-availability-range';
import { createComposerGuestSelection } from '../../../primitives/create-composer-guest-additions';
import { EventGuestPicker } from '../EventGuestsEditor';
import { initialGuestOptions } from '../event-form-model';
import { ComposerGuestPermissions } from '../parts/ComposerGuestPermissions';
import { ComposerGuestRows } from '../parts/ComposerGuestRows';

/**
 * The open guests group: the search field (its picker opens with the group),
 * one row per guest, then guest permissions.
 */
export function ComposerGuestsGroup() {
  const model = useCalendarComposer();
  const { current, added, disabled, selection } = createComposerGuestSelection(
    model.guests
  );
  const [open, setOpen] = createSignal(true);
  let trigger: HTMLButtonElement | undefined;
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
  const availability = useTeamAvailabilityQuery(
    () => composerAvailabilityRange(model.range, model.timeZone()),
    () => model.guests.options().map(composerGuestKey)
  );
  usePending('calendar.guest-availability', () => availability.isLoading);
  const busyIds = createMemo(
    () =>
      new Set(
        availability.isSuccess
          ? availability.data.members
              .filter((member) => member.busy.length > 0)
              .map((member) => member.userId)
          : []
      )
  );
  const close = () => {
    setOpen(false);
    trigger?.focus({ preventScroll: true });
  };
  return (
    <div class="flex min-w-0 flex-col gap-2">
      <Show when={!disabled()}>
        <Dropdown
          open={open()}
          onOpenChange={(next) => {
            if (next) beginInteraction('calendar.composer.guests.search').end();
            setOpen(next);
          }}
          placement="bottom-start"
        >
          <Dropdown.Trigger
            ref={trigger}
            variant="value"
            finish="flat"
            size="select"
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
                  onChange={(picked) => pickable().change(picked)}
                  onClose={close}
                  busy={(id) => busyIds().has(id)}
                />
              </EditorPopover>
            </MenuLayer>
          </Show>
        </Dropdown>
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
