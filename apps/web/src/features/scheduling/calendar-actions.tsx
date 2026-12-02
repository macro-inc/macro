import { ViewSidebar } from '@app/components/view-shell';
import { useConnectCalendar } from '@app/features/calendar/hooks/use-connect-calendar';
import { closeMenuWithoutCreatingEvent } from '@app/features/calendar/utils/open-event-outside-press';
import { t } from '@app/lib/i18n';
import { useNavigate } from '@app/lib/split-router';
import { bookingLinksRoute } from '@app/routes/routes';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Dropdown } from '@ui';
import { createSignal, For, Match, Show, Suspense, Switch } from 'solid-js';
import { copyBookingLink } from './booking-link';
import type { EventType } from './core/types';
import { usePersonalBookingProfile } from './queries/source';

function Actions(props: {
  sidebar?: boolean;
  compact?: boolean;
  iconOnly?: boolean;
}) {
  const user = useUserId();
  const navigate = useNavigate();
  const connectCalendar = useConnectCalendar();
  const personal = usePersonalBookingProfile(() => user() ?? '');
  const source = personal.profile;
  const [open, setOpen] = createSignal(false);
  // Closing the menu, or the account chooser it opens, hands focus back to
  // this button, and a tooltip shown before the menu opened would come back
  // with it; after a click elsewhere it then stays up away from the pointer.
  // The tooltip stays quiet until the pointer enters the button or keyboard
  // focus reaches it. The browser's :focus-visible tells keyboard focus apart,
  // not the app's data-modality: opening a menu dispatches a synthetic
  // ArrowDown, and a grid press the menu cancels fires no mousedown. That
  // cancelled press also leaves the focus handed back :focus-visible when the
  // menu was opened from the keyboard, so a close by a press outside the menu
  // keeps the tooltip quiet whatever the browser says.
  const [tooltipQuiet, setTooltipQuiet] = createSignal(false);
  let closedByOutsidePress = false;
  const changeOpen = (next: boolean) => {
    setOpen(next);
    if (next) closedByOutsidePress = false;
    else setTooltipQuiet(true);
  };

  const enabledLinks = () => {
    const profile = source.isSuccess ? source.data : undefined;
    if (!profile?.revision) return [];
    return profile.eventTypes.filter((e) => e.enabled);
  };

  const copyLink = async (event?: EventType) => {
    const profile = source.isSuccess ? source.data : undefined;
    if (!profile?.revision) {
      fireAndForget(navigate({ route: bookingLinksRoute }), 'scheduling');
      return;
    }

    await copyBookingLink(profile, event?.slug);
  };

  return (
    <Dropdown
      open={open()}
      onOpenChange={changeOpen}
      placement={props.sidebar ? 'bottom-start' : 'bottom-end'}
    >
      <Dropdown.Trigger
        aria-label={t('calendar.bookingLinks')}
        tooltip={{
          content: t('calendar.bookingLinks'),
          disabled: open() || tooltipQuiet(),
        }}
        onFocus={(event: FocusEvent) => {
          setTooltipQuiet(
            closedByOutsidePress ||
              !(
                event.currentTarget instanceof Element &&
                event.currentTarget.matches(':focus-visible')
              )
          );
          closedByOutsidePress = false;
        }}
        onPointerEnter={() => {
          closedByOutsidePress = false;
          setTooltipQuiet(false);
        }}
        variant={props.compact ? 'secondary' : 'ghost'}
        size={
          props.iconOnly
            ? 'icon-md'
            : props.sidebar || props.compact
              ? 'md'
              : 'lg'
        }
        class={
          props.sidebar
            ? 'h-(--sidebar-row-height) w-full justify-start gap-(--sidebar-label-gap) rounded-lg px-(--sidebar-item-inset) text-left font-normal touch:h-11'
            : props.compact
              ? 'shrink-0 px-2 text-sm'
              : 'shrink-0 px-2 text-sm lg:px-3'
        }
      >
        <Show
          when={props.sidebar}
          fallback={<LinkIcon class="size-5 mobile:size-6 lg:size-4" />}
        >
          <ViewSidebar.Icon>
            <LinkIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
          </ViewSidebar.Icon>
        </Show>
        <span
          class={
            props.sidebar
              ? 'min-w-0 flex-1 truncate'
              : props.compact
                ? props.iconOnly
                  ? 'sr-only'
                  : 'inline'
                : 'hidden lg:inline'
          }
        >
          {t('calendar.bookingLinks')}
        </span>
        <Show when={!props.iconOnly}>
          <CaretDownIcon class="size-4 shrink-0" />
        </Show>
      </Dropdown.Trigger>
      <Dropdown.Content
        onPointerDownOutside={(event) => {
          closedByOutsidePress = true;
          closeMenuWithoutCreatingEvent(event);
        }}
        class={
          props.sidebar
            ? 'w-[var(--kb-popper-anchor-width)] max-w-[calc(100vw-1rem)]'
            : 'min-w-48 max-w-[calc(100vw-1rem)]'
        }
      >
        <Dropdown.Group class="max-h-64 overflow-y-auto">
          <Switch
            fallback={
              <p class="px-2 py-1.5 text-ink-muted">
                {source.isPending
                  ? t('calendar.loadingBookingLinks')
                  : t('calendar.noActiveBookingLinks')}
              </p>
            }
          >
            <Match when={personal.canTakeBookings() === false}>
              <Dropdown.Item
                onSelect={() => fireAndForget(connectCalendar(), 'scheduling')}
              >
                <PlusIcon class="size-4 shrink-0" />
                {t('calendar.connectCalendar')}
              </Dropdown.Item>
            </Match>
            <Match when={enabledLinks().length > 0}>
              <For each={enabledLinks()}>
                {(event) => (
                  <Dropdown.Item
                    onSelect={() =>
                      fireAndForget(copyLink(event), 'scheduling')
                    }
                  >
                    <span class="min-w-0 truncate">{event.title}</span>
                  </Dropdown.Item>
                )}
              </For>
            </Match>
          </Switch>
        </Dropdown.Group>
        <Dropdown.Group>
          <Dropdown.Item
            onSelect={() => navigate({ route: bookingLinksRoute })}
          >
            <ArrowSquareOutIcon class="size-4 shrink-0" />
            {t('calendar.manageBookingLinks')}
          </Dropdown.Item>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
export function CalendarSchedulingActions(props: {
  sidebar?: boolean;
  compact?: boolean;
  iconOnly?: boolean;
}) {
  return (
    <Suspense>
      <Actions
        sidebar={props.sidebar}
        compact={props.compact}
        iconOnly={props.iconOnly}
      />
    </Suspense>
  );
}
