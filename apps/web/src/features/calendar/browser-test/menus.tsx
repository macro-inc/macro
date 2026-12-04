import '@fontsource-variable/inter';
import '../../../index.css';
import { ContextMenuContent } from '@core/component/ContextMenu';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { ContextMenu } from '@kobalte/core/context-menu';
import { Popover } from '@kobalte/core/popover';
import { queryClient } from '@queries/client';
import type { ContactFilterSourceFactory } from '@queries/contacts/filter-source';
import { createContactFilterSource } from '@queries/contacts/filter-source';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Dialog, Dropdown, Layer, MenuLayer } from '@ui';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarCreateMenu } from '../../calendar-view/components/CalendarCreateMenu';
import {
  CalendarSearchFilters,
  DEFAULT_CALENDAR_SEARCH_FILTERS,
} from '../../calendar-view/components/CalendarSearchFilters';
import { CalendarEmbed } from '../components/CalendarEmbed';
import { CalendarColorPicker } from '../components/calendar-color-picker';
import { MonthYearPickerPopover } from '../components/month-picker/MonthPickerPopover';
import { consumeSuppressedCalendarDateSelection } from '../utils/open-event-outside-press';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const JANUARY_2030 = new Date(2030, 0, 2);

// No account means the directory queries stay disabled, while the real people
// submenu still accepts manually entered addresses without a service.
const offlinePeopleSource: ContactFilterSourceFactory = (selected, enabled) =>
  createContactFilterSource(() => ({}), selected, enabled);

function StackedDropdown(props: {
  name: string;
  high?: boolean;
  local?: boolean;
}) {
  return (
    <Dropdown>
      <Dropdown.Trigger variant="secondary" size="md">
        {props.name}
      </Dropdown.Trigger>
      <Dropdown.Content
        data-stack={`${props.name}-root`}
        portalScope={props.local ? 'local' : undefined}
        style={props.high ? { 'z-index': '2000' } : undefined}
        class="min-w-48"
      >
        <Dropdown.Group>
          <Dropdown.Sub gutter={-85}>
            <Dropdown.SubTrigger>First level</Dropdown.SubTrigger>
            <Dropdown.SubContent
              data-stack={`${props.name}-first`}
              class="min-w-48"
            >
              <Dropdown.Group>
                <Dropdown.Sub gutter={-85}>
                  <Dropdown.SubTrigger>Second level</Dropdown.SubTrigger>
                  <Dropdown.SubContent
                    data-stack={`${props.name}-second`}
                    class="min-w-48"
                  >
                    <Dropdown.Group>
                      <Dropdown.Item>Last level</Dropdown.Item>
                    </Dropdown.Group>
                  </Dropdown.SubContent>
                </Dropdown.Sub>
              </Dropdown.Group>
            </Dropdown.SubContent>
          </Dropdown.Sub>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}

function StackedContextMenu() {
  return (
    <ContextMenu>
      <ContextMenu.Trigger
        as="button"
        type="button"
        class="rounded-lg border p-2"
      >
        Right-click calendar
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenuContent class="min-w-48 stack-context-root !z-[2000]">
          <ContextMenu.Sub gutter={-85}>
            <ContextMenu.SubTrigger class="p-2">
              First level
            </ContextMenu.SubTrigger>
            <ContextMenuContent submenu class="min-w-48 stack-context-first">
              <ContextMenu.Sub gutter={-85}>
                <ContextMenu.SubTrigger class="p-2">
                  Second level
                </ContextMenu.SubTrigger>
                <ContextMenuContent
                  submenu
                  class="min-w-48 stack-context-second"
                >
                  <ContextMenu.Item class="p-2">Last level</ContextMenu.Item>
                </ContextMenuContent>
              </ContextMenu.Sub>
            </ContextMenuContent>
          </ContextMenu.Sub>
        </ContextMenuContent>
      </ContextMenu.Portal>
    </ContextMenu>
  );
}

/**
 * A selectable week grid under the calendar's own New menu and color picker
 * (non-modal), the month picker and a modal menu like Booking links, wired as
 * the calendar page wires the grid: a selection the dismissing press armed is
 * dropped, and any other is listed as a new event.
 */
function Fixture() {
  const [created, setCreated] = createSignal<string[]>([]);
  const [monthOpen, setMonthOpen] = createSignal(false);
  const [color, setColor] = createSignal('#609fe2');
  const [dialogOpen, setDialogOpen] = createSignal(false);
  const [popoverOpen, setPopoverOpen] = createSignal(false);
  const [composerOpen, setComposerOpen] = createSignal(false);
  const [filters, setFilters] = createSignal(DEFAULT_CALENDAR_SEARCH_FILTERS);
  return (
    <main class="calendar-view flex h-dvh flex-col gap-2 bg-page p-4 text-ink">
      {/* The production people submenu sits beside its parent; overlap it in
          this fixture to test which portal actually wins the hit test. */}
      <style>{`[data-calendar-search-filters]:has(input[aria-label="Search organizer contacts"]) { margin-left: -85px; }`}</style>
      <header class="flex items-center gap-2">
        <Layer depth={0}>
          <StackedDropdown name="Page-layer dropdown" />
        </Layer>
        <MonthYearPickerPopover
          open={monthOpen()}
          onOpenChange={setMonthOpen}
          value={JANUARY_2030}
          today={JANUARY_2030}
          onChange={() => {}}
          triggerSize="md"
        >
          January 2030
        </MonthYearPickerPopover>
        <Dropdown>
          <Dropdown.Trigger variant="secondary" size="md">
            Modal menu
          </Dropdown.Trigger>
          <Dropdown.Content>
            <Dropdown.Item>Item</Dropdown.Item>
          </Dropdown.Content>
        </Dropdown>
        <CalendarColorPicker
          label="Work calendar color"
          color={color()}
          overridden={false}
          onChange={(next) => setColor(next ?? '#609fe2')}
        />
        <CalendarCreateMenu presentation="toolbar">
          <Dropdown.Item>Event</Dropdown.Item>
        </CalendarCreateMenu>
        <CalendarSearchFilters
          value={filters()}
          onChange={setFilters}
          createPeopleSource={offlinePeopleSource}
        />
        <StackedDropdown name="Stacked calendar menu" high />
        <StackedContextMenu />
        <Popover open={popoverOpen()} onOpenChange={setPopoverOpen}>
          <Popover.Trigger>Popover menus</Popover.Trigger>
          <Popover.Portal>
            <Popover.Content class="portal-scope z-modal rounded-xl border bg-page p-5">
              <Popover.Title class="sr-only">Calendar popover</Popover.Title>
              <StackedDropdown name="Popover dropdown" local />
            </Popover.Content>
          </Popover.Portal>
        </Popover>
        <button type="button" onClick={() => setDialogOpen(true)}>
          Dialog menus
        </button>
        <Dialog
          open={dialogOpen()}
          onOpenChange={setDialogOpen}
          aria-label="Calendar dialog"
        >
          <div class="p-6">
            <StackedDropdown name="Dialog dropdown" local />
          </div>
        </Dialog>
        {/* This popover approximates the composer's depth and portal scope; it is not the actual composer. */}
        <Popover open={composerOpen()} onOpenChange={setComposerOpen}>
          <Popover.Trigger>Composer-style approximation menus</Popover.Trigger>
          <Popover.Portal>
            <Layer depth={3}>
              <Popover.Content
                data-composer-style-approximation-surface
                class="portal-scope menu-surface z-modal rounded-3xl p-6"
              >
                <Popover.Title class="sr-only">
                  Composer-style approximation
                </Popover.Title>
                <StackedDropdown name="Composer-style dropdown" local />
                <Popover>
                  <Popover.Trigger>Composer raw menu</Popover.Trigger>
                  <Popover.Portal>
                    <MenuLayer>
                      <Popover.Content
                        class="menu-surface z-modal p-3"
                        data-raw-composer-menu
                      >
                        <Popover.Title>Composer raw menu</Popover.Title>
                        <StackedDropdown name="Raw menu dropdown" />
                      </Popover.Content>
                    </MenuLayer>
                  </Popover.Portal>
                </Popover>
              </Popover.Content>
            </Layer>
          </Popover.Portal>
        </Popover>
        <ul aria-label="New events" class="ml-auto flex gap-2 text-sm">
          <For each={created()}>{(start) => <li>{start}</li>}</For>
        </ul>
      </header>
      <div class="min-h-0 flex-1">
        <CalendarEmbed
          initialDate={JANUARY_2030}
          events={[]}
          eventsById={new Map()}
          settings={{
            initialView: 'timeGridWeek',
            showDayHeaders: true,
            showWeekends: true,
            weekStartsOn: 0,
            timeFormat: '12-hour',
          }}
          selection={{
            color: '#609fe2',
            onDateSelect: (selection) => {
              selection.view.calendar.unselect();
              if (consumeSuppressedCalendarDateSelection()) return;
              setCreated((list) => [...list, selection.startStr]);
            },
          }}
        />
      </div>
    </main>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <Fixture />
      </QueryClientProvider>
    ),
    root
  );
