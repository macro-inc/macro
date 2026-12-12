/**
 * @vitest-environment jsdom
 */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  findCalendarEventChip,
  findCalendarEventOccurrenceChip,
  focusEventAfterEditorCloses,
  isKeyboardActivation,
  leaveSurfaceByTab,
  resolveComposerReturnFocus,
} from './composer-focus';

afterEach(() => {
  document.body.replaceChildren();
});

describe('isKeyboardActivation', () => {
  it('recognises Enter and Space keydown events from FullCalendar chips', () => {
    expect(
      isKeyboardActivation(new KeyboardEvent('keydown', { key: 'Enter' }))
    ).toBe(true);
    expect(
      isKeyboardActivation(new KeyboardEvent('keydown', { key: ' ' }))
    ).toBe(true);
  });

  it('recognises keyboard-synthesised button clicks with detail 0 and empty pointerType', () => {
    const click = new MouseEvent('click', { detail: 0 });
    expect(isKeyboardActivation(click)).toBe(true);

    Object.defineProperty(click, 'pointerType', { value: '' });
    expect(isKeyboardActivation(click)).toBe(true);
  });

  it('rejects mouse and touch clicks', () => {
    expect(isKeyboardActivation(new MouseEvent('click', { detail: 1 }))).toBe(
      false
    );

    const touchClick = new MouseEvent('click', { detail: 0 });
    Object.defineProperty(touchClick, 'pointerType', { value: 'touch' });
    expect(isKeyboardActivation(touchClick)).toBe(false);

    const mouseClick = new MouseEvent('click', { detail: 0 });
    Object.defineProperty(mouseClick, 'pointerType', { value: 'mouse' });
    expect(isKeyboardActivation(mouseClick)).toBe(false);
  });
});

describe('resolveComposerReturnFocus', () => {
  it('returns the opener element or lazy lookup when connected and enabled', () => {
    const button = document.createElement('button');
    const fallback = document.createElement('div');
    document.body.append(button, fallback);

    expect(resolveComposerReturnFocus(button, fallback)).toBe(button);
    expect(resolveComposerReturnFocus(() => button, fallback)).toBe(button);
  });

  it('falls back when the opener is disconnected, disabled, inside an inert container, or the page itself', () => {
    const disconnected = document.createElement('button');
    const disabled = document.createElement('button');
    disabled.disabled = true;
    const inertWrapper = document.createElement('div');
    inertWrapper.setAttribute('inert', '');
    const inertButton = document.createElement('button');
    inertWrapper.append(inertButton);
    const fallback = document.createElement('div');
    document.body.append(disabled, inertWrapper, fallback);

    expect(resolveComposerReturnFocus(disconnected, fallback)).toBe(fallback);
    expect(resolveComposerReturnFocus(disabled, fallback)).toBe(fallback);
    expect(resolveComposerReturnFocus(inertButton, fallback)).toBe(fallback);
    expect(resolveComposerReturnFocus(document.body, fallback)).toBe(fallback);
    expect(resolveComposerReturnFocus(disconnected, undefined)).toBeUndefined();
  });
});

describe('findCalendarEventChip', () => {
  it('finds an active grid chip and skips chips inside inert pages', () => {
    const root = document.createElement('div');
    const inertPage = document.createElement('div');
    inertPage.setAttribute('inert', '');
    const staleChip = document.createElement('a');
    staleChip.dataset.calendarEventId = '["evt-1","2026-12-10T10:00:00Z"]';
    inertPage.append(staleChip);

    const activePage = document.createElement('div');
    const liveChip = document.createElement('a');
    liveChip.dataset.calendarEventId = '["evt-1","2026-12-10T10:00:00Z"]';
    activePage.append(liveChip);

    root.append(inertPage, activePage);
    document.body.append(root);

    expect(
      findCalendarEventChip(root, '["evt-1","2026-12-10T10:00:00Z"]')
    ).toBe(liveChip);
  });

  it('finds an agenda occurrence button when no grid chip matches', () => {
    const root = document.createElement('div');
    const row = document.createElement('div');
    row.dataset.agendaOccurrence = '["evt-2","2026-12-10T14:00:00Z"]';
    const button = document.createElement('button');
    row.append(button);
    root.append(row);
    document.body.append(root);

    expect(
      findCalendarEventChip(root, '["evt-2","2026-12-10T14:00:00Z"]')
    ).toBe(button);
  });
});

describe('leaveSurfaceByTab', () => {
  // jsdom lays nothing out, so the tab order would count every control hidden.
  const layout = Object.getOwnPropertyDescriptor(
    Element.prototype,
    'getClientRects'
  );
  beforeEach(() => {
    Object.defineProperty(Element.prototype, 'getClientRects', {
      configurable: true,
      value: () => [new DOMRect(0, 0, 1, 1)],
    });
  });
  afterEach(() => {
    if (layout)
      Object.defineProperty(Element.prototype, 'getClientRects', layout);
  });

  const tab = (target: HTMLElement, shiftKey = false) => {
    const event = new KeyboardEvent('keydown', {
      key: 'Tab',
      shiftKey,
      bubbles: true,
      cancelable: true,
    });
    target.focus();
    target.dispatchEvent(event);
    return event;
  };

  // The page as the calendar lays it out: the sidebar, the event that opened
  // the surface, what follows it, and the surface portaled after them all.
  const page = () => {
    const sidebar = document.createElement('button');
    const anchor = document.createElement('button');
    const next = document.createElement('button');
    const surface = document.createElement('div');
    surface.setAttribute('role', 'dialog');
    surface.tabIndex = -1;
    const first = document.createElement('button');
    const middle = document.createElement('button');
    const last = document.createElement('button');
    const menu = document.createElement('div');
    menu.setAttribute('role', 'dialog');
    const menuItem = document.createElement('button');
    menu.append(menuItem);
    const popup = document.createElement('div');
    popup.setAttribute('data-popper-positioner', '');
    const option = document.createElement('button');
    popup.append(option);
    surface.append(first, middle, last, menu, popup);
    document.body.append(sidebar, anchor, next, surface);
    surface.addEventListener('keydown', (event) =>
      leaveSurfaceByTab(event, surface, () => anchor)
    );
    return { anchor, next, surface, first, middle, last, menuItem, option };
  };

  it('goes back to what opened the surface on Shift+Tab from its start', () => {
    const { anchor, surface, first } = page();

    expect(tab(first, true).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(anchor);

    expect(tab(surface, true).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(anchor);
  });

  it('goes on to what follows the opener on Tab past its end', () => {
    const { next, last } = page();

    expect(tab(last).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(next);
  });

  it('leaves Tab inside the surface and its menus alone', () => {
    const { middle, menuItem, option } = page();

    expect(tab(middle, true).defaultPrevented).toBe(false);
    expect(tab(middle).defaultPrevented).toBe(false);
    expect(tab(menuItem, true).defaultPrevented).toBe(false);
    expect(tab(menuItem).defaultPrevented).toBe(false);
    expect(tab(option).defaultPrevented).toBe(false);
  });
});

const chip = (eventId: string, occurrenceKey: string) => {
  const element = document.createElement('div');
  element.tabIndex = 0;
  element.dataset.calendarEventId = JSON.stringify([eventId, occurrenceKey]);
  return element;
};

describe('findCalendarEventOccurrenceChip', () => {
  it('finds a chip of any occurrence of the event, not of an event whose id starts the same', () => {
    const other = chip('evt-10', '2026-12-10');
    const first = chip('evt-1', '2026-12-11');
    document.body.append(other, first, chip('evt-1', '2026-12-12'));

    expect(findCalendarEventOccurrenceChip(document, 'evt-1')).toBe(first);
  });

  it('finds the button of an agenda row and skips inert pages', () => {
    const inert = document.createElement('div');
    inert.setAttribute('inert', '');
    inert.append(chip('evt-1', '2026-12-11'));
    const row = document.createElement('div');
    row.dataset.agendaOccurrence = JSON.stringify(['evt-1', '2026-12-11']);
    const button = document.createElement('button');
    row.append(button);
    document.body.append(inert, row);

    expect(findCalendarEventOccurrenceChip(document, 'evt-1')).toBe(button);
  });
});

describe('focusEventAfterEditorCloses', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(async () => {
    await vi.runAllTimersAsync();
    vi.useRealTimers();
  });

  const advance = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
  const page = () => {
    const calendar = document.createElement('div');
    calendar.tabIndex = -1;
    const editor = document.createElement('div');
    const done = document.createElement('button');
    editor.append(done);
    document.body.append(calendar, editor);
    done.focus();
    return { calendar, editor, done };
  };
  const start = (calendar: HTMLElement, editor: HTMLElement) =>
    focusEventAfterEditorCloses(editor, {
      calendar,
      eventId: 'new',
      occurrenceKey: '2026-12-16',
      openedFromId: JSON.stringify(['old', '2026-12-16']),
    });

  it('focuses the event once the editor has closed', async () => {
    const { calendar, editor } = page();
    const replacement = chip('new', '2026-12-16');
    calendar.append(replacement);
    start(calendar, editor);
    await advance();
    expect(document.activeElement).not.toBe(replacement);

    editor.remove();
    await advance();
    expect(document.activeElement).toBe(replacement);
  });

  it('waits for the calendar to draw the event', async () => {
    const { calendar, editor } = page();
    start(calendar, editor);
    editor.remove();
    calendar.focus();
    await advance(2_000);

    const replacement = chip('new', '2026-12-16');
    calendar.append(replacement);
    await advance();
    expect(document.activeElement).toBe(replacement);
  });

  it('looks only in its calendar and prefers the occurrence the editor was opened on', async () => {
    const { calendar, editor } = page();
    const elsewhere = chip('new', '2026-12-16');
    const monday = chip('new', '2026-12-14');
    const thursday = chip('new', '2026-12-16');
    document.body.prepend(elsewhere);
    calendar.append(monday, thursday);
    start(calendar, editor);
    editor.remove();
    await advance();

    expect(document.activeElement).toBe(thursday);
  });

  it('moves focus on from the chip the editor was opened from', async () => {
    const { calendar, editor } = page();
    const openedFrom = chip('old', '2026-12-16');
    calendar.append(openedFrom);
    start(calendar, editor);
    editor.remove();
    openedFrom.focus();
    await advance();

    const replacement = chip('new', '2026-12-16');
    calendar.append(replacement);
    await advance();
    expect(document.activeElement).toBe(replacement);
  });

  it('holds the chip while a closing sheet hands focus back to the page, then lets go', async () => {
    const { calendar, editor } = page();
    const replacement = chip('new', '2026-12-16');
    calendar.append(replacement);
    start(calendar, editor);
    editor.remove();
    await advance();
    expect(document.activeElement).toBe(replacement);

    replacement.blur();
    await advance();
    expect(document.activeElement).toBe(replacement);

    await advance(1_000);
    replacement.blur();
    await advance();
    expect(document.activeElement).toBe(document.body);
  });

  it('gives up five seconds after Done', async () => {
    const { calendar, editor } = page();
    start(calendar, editor);
    editor.remove();
    await advance(5_000);

    calendar.append(chip('new', '2026-12-16'));
    await advance();
    expect(document.activeElement).toBe(document.body);
  });

  it('leaves focus the person moved, and stops at their next press', async () => {
    const { calendar, editor } = page();
    const search = document.createElement('input');
    document.body.append(search);
    start(calendar, editor);
    editor.remove();
    search.focus();
    await advance();
    calendar.append(chip('new', '2026-12-16'));
    await advance();
    expect(document.activeElement).toBe(search);

    const again = page();
    start(again.calendar, again.editor);
    again.editor.remove();
    again.calendar.focus();
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
    again.calendar.append(chip('new', '2026-12-16'));
    await advance();
    expect(document.activeElement).toBe(again.calendar);
  });
});
