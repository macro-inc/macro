import '@fontsource-variable/inter';
import '../../../index.css';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Dropdown } from '@ui';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { CalendarCreateMenu } from '../../calendar-view/components/CalendarCreateMenu';
import { CalendarEmbed } from '../components/CalendarEmbed';
import { CalendarColorPicker } from '../components/calendar-color-picker';
import { MonthYearPickerPopover } from '../components/month-picker/MonthPickerPopover';
import { consumeSuppressedCalendarDateSelection } from '../utils/open-event-outside-press';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

const JANUARY_2030 = new Date(2030, 0, 2);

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
  return (
    <main class="calendar-view flex h-dvh flex-col gap-2 bg-page p-4 text-ink">
      <header class="flex items-center gap-2">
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
