import { t } from '@app/lib/i18n';
import { createHotkeyGroup, registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { onCleanup } from 'solid-js';
import type { CalendarPeriodView } from '../types';

interface CalendarHotkeyHandlers {
  scopeId: string;
  changeView: (view: CalendarPeriodView) => void;
  previousPeriod: () => unknown;
  nextPeriod: () => unknown;
  navigateToToday: () => void;
  goToDate: () => void;
}

const VIEW_HOTKEYS = [
  {
    hotkey: 'd',
    token: TOKENS.calendar.view.day,
    description: 'Day view',
    view: 'timeGridDay',
  },
  {
    hotkey: 'w',
    token: TOKENS.calendar.view.week,
    description: 'Week view',
    view: 'timeGridWeek',
  },
  {
    hotkey: 'm',
    token: TOKENS.calendar.view.month,
    description: 'Month view',
    view: 'dayGridMonth',
  },
] as const satisfies ReadonlyArray<{
  hotkey: 'd' | 'w' | 'm';
  token: (typeof TOKENS.calendar.view)[keyof typeof TOKENS.calendar.view];
  description: string;
  view: CalendarPeriodView;
}>;

/** Registers keyboard navigation for the current calendar component. */
export function useCalendarHotkeys(handlers: CalendarHotkeyHandlers) {
  const group = createHotkeyGroup();
  const canPageWithKey = (event?: KeyboardEvent) => {
    if (!event || (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight'))
      return true;
    // App hotkeys run in capture phase, before date grids and popup widgets
    // can consume arrows. Leave their keys to the focused control.
    return !(
      event.target instanceof Element &&
      event.target.closest(
        'input, textarea, select, [contenteditable]:not([contenteditable="false"]), [aria-haspopup][aria-expanded="true"], [role="grid"], [role="dialog"], [role="listbox"], [role="menu"], [role="spinbutton"], [role="tablist"], [role="combobox"], [role="tree"], [role="toolbar"], [role="radiogroup"], [role="slider"]'
      )
    );
  };

  for (const command of VIEW_HOTKEYS) {
    group.add(
      registerHotkey({
        scopeId: handlers.scopeId,
        hotkey: command.hotkey,
        hotkeyToken: command.token,
        description: command.description,
        keyDownHandler: () => {
          handlers.changeView(command.view);
          return true;
        },
      })
    );
  }

  // 'k'/'j' are vim-style aliases for the same paging, so the keys that step
  // through soup lists also step through calendar periods.
  group.add(
    registerHotkey({
      scopeId: handlers.scopeId,
      hotkey: ['p', 'k', 'arrowleft'],
      hotkeyToken: TOKENS.calendar.period.previous,
      description: 'Previous period',
      keyDownHandler: (event) => {
        if (!canPageWithKey(event)) return false;
        fireAndForget(
          Promise.resolve(handlers.previousPeriod()),
          'calendar-previous-period'
        );
        return true;
      },
    })
  );

  group.add(
    registerHotkey({
      scopeId: handlers.scopeId,
      hotkey: ['n', 'j', 'arrowright'],
      hotkeyToken: TOKENS.calendar.period.next,
      description: 'Next period',
      keyDownHandler: (event) => {
        if (!canPageWithKey(event)) return false;
        fireAndForget(
          Promise.resolve(handlers.nextPeriod()),
          'calendar-next-period'
        );
        return true;
      },
    })
  );

  group.add(
    registerHotkey({
      scopeId: handlers.scopeId,
      hotkey: 't',
      hotkeyToken: TOKENS.calendar.period.today,
      description: 'Go to today',
      keyDownHandler: () => {
        handlers.navigateToToday();
        return true;
      },
    })
  );

  group.add(
    registerHotkey({
      scopeId: handlers.scopeId,
      hotkey: 'y',
      hotkeyToken: TOKENS.calendar.goToDate,
      description: () => t('calendar.goToDate'),
      keyDownHandler: () => {
        if (isTouchDevice()) return false;
        handlers.goToDate();
        return true;
      },
    })
  );
  onCleanup(() => group.dispose());
}
