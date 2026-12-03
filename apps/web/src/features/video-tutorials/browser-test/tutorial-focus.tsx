import '@fontsource-variable/inter';
import '@app/index.css';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { TutorialRow, TutorialSidebarItem } from '../views/BlockTutorial';

/** A list that takes the keyboard itself, as the app's lists do. */
function Grid(props: { label: string; rows: string[] }) {
  return (
    <div role="grid" aria-label={props.label} tabIndex={0} class="p-2">
      <For each={props.rows}>
        {(name) => (
          <div role="row">
            <div role="gridcell">{name}</div>
          </div>
        )}
      </For>
    </div>
  );
}

const [calendarKey, setCalendarKey] = createSignal('');

/**
 * Calendar's shape: a sidebar tutorial with no list beside it, in a view that
 * takes the keyboard and has keys of its own.
 */
function CalendarView() {
  const [attach, scopeId] = useHotkeyDOMScope('calendar');
  registerHotkey({
    hotkey: 't',
    scopeId,
    description: 'Today',
    keyDownHandler: () => {
      setCalendarKey('Today');
      return true;
    },
  });
  return (
    <section
      ref={attach}
      aria-label="Calendar"
      tabIndex={-1}
      class="w-56 outline-none"
    >
      <TutorialSidebarItem tutorial="calendar" />
      <output data-testid="calendar-key">{calendarKey()}</output>
    </section>
  );
}

/**
 * One pane each, as the app's splits: Drive's sidebar group of tutorials
 * beside the files, a list with its tutorial row pinned above it (Tasks), and
 * Calendar.
 */
function Fixture() {
  // As the app's root and layout set up hotkeys.
  useHotKeyRoot();
  attachGlobalDOMScope(document.body);
  return (
    <div class="flex gap-6 p-6 text-sm">
      <div data-split-id="drive" tabIndex={-1}>
        <section aria-label="Drive" class="flex gap-4">
          <aside class="w-56">
            <nav aria-label="Watch tutorial" class="flex flex-col">
              <TutorialSidebarItem tutorial="docs" named />
              <TutorialSidebarItem tutorial="spreadsheets" named />
            </nav>
          </aside>
          <Grid label="Files" rows={['Budget 2026', 'Hiring plan']} />
        </section>
      </div>
      <div data-split-id="tasks" tabIndex={-1}>
        <section aria-label="Tasks" class="w-[40rem] soup-list">
          <TutorialRow tutorial="tasks" />
          <Grid label="Tasks" rows={['Write the brief', 'Review the plan']} />
        </section>
      </div>
      <div data-split-id="calendar" tabIndex={-1}>
        <CalendarView />
      </div>
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
