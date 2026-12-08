import { t } from '@app/lib/i18n';
import { TraceFlow } from '@app/observability/flow';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import ShieldIcon from '@icon/system/regular/shield-check.svg';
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
import { useComposerSummaryText } from './composer-summary-text';
import { PhoneSummary } from './PhoneSummary';

/**
 * Opened by a press, the people page opens with the group; started open, the
 * group waits for a press on "Add guests".
 */
export function PhoneGuestsGroup(props: { defaultOpen?: boolean } = {}) {
  const model = useCalendarComposer();
  const menus = usePhoneComposerMenu();
  const [open, setOpen] = createSignal(props.defaultOpen ?? false);
  const { current, added, disabled, selection } = createComposerGuestSelection(
    model.guests
  );
  const permissions = createComposerGuestPermissions({
    value: () => model.guestPolicy.value,
    disabled: () => model.guestPolicy.disabled,
    onChange: model.guestPolicy.onChange,
  });
  let picker: HTMLDivElement | undefined;
  let group: HTMLDivElement | undefined;
  const reveal = () => {
    setOpen(true);
    queueMicrotask(() => {
      const add = picker?.querySelector<HTMLButtonElement>('button');
      // Someone who can't add guests reads the list: focus stays in the
      // group the summary opened rather than falling to the page.
      if (add) add.click();
      else group?.focus({ preventScroll: true });
    });
  };
  const summary = useComposerSummaryText();
  const showsPermissions = () =>
    open() && model.guests.selected.length > 0 && model.showsGuestPolicy();
  return (
    <>
      <SheetGroup aria-label={t('mobile.people')}>
        <Show
          when={open()}
          fallback={
            <PhoneSummary
              name="guests"
              icon={<UsersIcon class="size-4" />}
              disabled={model.formIsDisabled()}
              title={
                model.guests.selected.length
                  ? t('calendar.guestCount', {
                      count: model.guests.selected.length,
                    })
                  : t('calendar.guestSummaryEmpty')
              }
              detail={
                model.guests.selected.length ? summary.guestDetail() : undefined
              }
              empty={model.guests.selected.length === 0}
              onOpen={reveal}
            />
          }
        >
          <div
            ref={group}
            role="group"
            aria-label={t('calendar.guests')}
            tabindex="-1"
            class="outline-none"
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
            {/* No height while no one but the organizer is listed. */}
            <SheetRow class="min-h-0">
              <ComposerGuestRows selected={model.guests.selected} sheet />
            </SheetRow>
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
          </div>
        </Show>
      </SheetGroup>
      <Show when={showsPermissions()}>
        <SheetGroup aria-label={t('calendar.guestPermissions')}>
          <SheetRow icon={<ShieldIcon class="size-4" />} class="min-h-8">
            <span class="text-xs text-ink-muted">
              {t('calendar.guestsCan')}
            </span>
          </SheetRow>
          <For each={GUEST_PERMISSIONS}>
            {(permission) => (
              <SheetRow>
                <Checkbox
                  size="lg"
                  class="min-h-11 w-full flex-row-reverse justify-between"
                  checked={model.guestPolicy.value[permission.key]}
                  disabled={permissions.isDisabled(permission.key)}
                  onChange={(checked) =>
                    permissions.change(permission.key, checked)
                  }
                >
                  <Checkbox.Control />
                  <Checkbox.Label>{t(permission.label)}</Checkbox.Label>
                </Checkbox>
              </SheetRow>
            )}
          </For>
        </SheetGroup>
      </Show>
    </>
  );
}
