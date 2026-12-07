import { formatDuration } from '@app/components/date-time-range/time-options';
import { interfaceLanguageReady, setInterfaceLanguage } from '@app/lib/i18n';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DateField, StartDue } from '../../utils/start-due';
import { PropertyDateSelector } from './PropertyDateSelector';
import { StartDueSelector } from './StartDueSelector';

type Change = { dates: StartDue; changed: DateField[] };

class ObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}

function renderSelector(initial: StartDue, field: DateField) {
  const changes: Change[] = [];
  const onClose = vi.fn();
  const [dates, setDates] = createSignal(initial);
  render(() => (
    <StartDueSelector
      dates={dates()}
      field={field}
      onChange={(next, changed) => {
        changes.push({ dates: next, changed });
        setDates(next);
      }}
      onClose={onClose}
    />
  ));
  return { changes, onClose };
}

const search = () => screen.getByPlaceholderText(/^Set /);
const rows = () =>
  screen.getAllByRole('option').map((row) => row.textContent ?? '');
// Days of the months either side are drawn too, disabled.
const day = (date: number) => {
  const cell = screen
    .getAllByRole('gridcell', { name: String(date) })
    .find((candidate) => !candidate.hasAttribute('disabled'));
  if (!cell) throw new Error(`No day ${date} in this month`);
  return cell;
};

describe('StartDueSelector', () => {
  beforeEach(() => {
    vi.stubGlobal('IntersectionObserver', ObserverStub);
    Element.prototype.scrollIntoView = vi.fn();
    vi.useFakeTimers({ toFake: ['Date'] });
    // A Friday, 10am.
    vi.setSystemTime(new Date(2026, 10, 20, 10));
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    setInterfaceLanguage('en');
  });

  it("lists this date's suggestions, one per day, with no text the row already says", () => {
    renderSelector({ start: new Date(2026, 10, 18), due: null }, 'due');

    expect(search().getAttribute('placeholder')).toBe('Set due date…');
    expect(rows()).toEqual([
      'Today',
      'Tomorrow',
      'In 2 daysSun, Nov 22',
      'In 1 weekFri, Nov 27',
      // Presets on the same moment count once (#14117), so the list reaches
      // one more distinct day.
      'In 2 weeksFri, Dec 4',
      'Pick a date…',
      'Add time',
    ]);
    expect(screen.queryByText(/Current/)).toBeNull();
  });

  it('lists a typed weekday once, with the date it lands on', () => {
    renderSelector({ start: null, due: new Date(2026, 10, 25) }, 'start');

    fireEvent.input(search(), { target: { value: 'fri' } });

    expect(rows()).toEqual(['FridayNov 27', 'Pick a date…', 'Add time']);
  });

  it('sets only this date from a suggestion, a start at the start of its day, and closes', () => {
    const { changes, onClose } = renderSelector(
      { start: null, due: new Date(2026, 10, 30, 23, 59) },
      'start'
    );

    fireEvent.click(screen.getByRole('option', { name: 'Tomorrow' }));

    expect(changes).toEqual([
      {
        dates: {
          start: new Date(2026, 10, 21),
          due: new Date(2026, 10, 30, 23, 59),
        },
        changed: ['start'],
      },
    ]);
    expect(onClose).toHaveBeenCalled();
  });

  it('marks the other date in the calendar and tints the span to it', () => {
    renderSelector(
      { start: new Date(2026, 10, 23), due: new Date(2026, 10, 25) },
      'due'
    );

    fireEvent.click(screen.getByRole('option', { name: 'Pick a date…' }));

    expect(day(25).getAttribute('aria-selected')).toBe('true');
    expect(day(23).getAttribute('aria-selected')).toBe('false');
    expect(day(23).hasAttribute('data-highlighted-range')).toBe(true);
    expect(day(24).hasAttribute('data-highlighted-range')).toBe(true);
    expect(day(26).hasAttribute('data-highlighted-range')).toBe(false);
  });

  it('pulls the start back to a due day picked before it, and keeps the pick as the due date', () => {
    const { changes, onClose } = renderSelector(
      { start: new Date(2026, 10, 23), due: new Date(2026, 10, 25) },
      'due'
    );

    fireEvent.click(screen.getByRole('option', { name: 'Pick a date…' }));
    fireEvent.click(day(18));

    expect(changes).toEqual([
      {
        dates: { start: new Date(2026, 10, 18), due: new Date(2026, 10, 18) },
        changed: ['start', 'due'],
      },
    ]);
    expect(onClose).toHaveBeenCalled();
  });

  it('moves the due date with a start day picked after it, keeping the days between', () => {
    const { changes } = renderSelector(
      { start: new Date(2026, 10, 23), due: new Date(2026, 10, 27) },
      'start'
    );

    fireEvent.click(screen.getByRole('option', { name: 'Pick a date…' }));
    fireEvent.click(day(30));

    expect(changes).toEqual([
      {
        dates: { start: new Date(2026, 10, 30), due: new Date(2026, 11, 4) },
        changed: ['start', 'due'],
      },
    ]);
  });

  it('gives only this date a time with Add time, then lists its times', () => {
    const { changes, onClose } = renderSelector(
      { start: new Date(2026, 10, 23), due: new Date(2026, 10, 27) },
      'start'
    );

    fireEvent.click(screen.getByRole('option', { name: 'Add time' }));

    expect(changes).toEqual([
      {
        dates: {
          start: new Date(2026, 10, 23, 11),
          due: new Date(2026, 10, 27),
          timed: true,
          wholeDay: 'due',
        },
        changed: ['start'],
      },
    ]);
    expect(onClose).not.toHaveBeenCalled();
    expect(search().getAttribute('placeholder')).toBe('Set start time…');
    expect(
      screen.getByRole('button', { name: /^Change day/ }).textContent
    ).toBe('Change dayMon, Nov 23');
    screen.getByRole('button', { name: 'Remove time' });
    screen.getByRole('button', { name: 'Clear date' });
  });

  it("lists due times on a timed start's day with the length each gives", () => {
    renderSelector(
      {
        start: new Date(2026, 10, 26, 14),
        due: new Date(2026, 10, 26, 16),
        timed: true,
      },
      'due'
    );

    expect(search().getAttribute('placeholder')).toBe('Set due time…');
    expect(screen.getByRole('option', { name: /^4:00 PM/ }).textContent).toBe(
      '4:00 PM2h'
    );
  });

  // The picker isn't translated yet: German lengths ("2 Std.") beside its
  // English labels would mix two languages in one list.
  it('keeps the lengths English in another interface language', async () => {
    setInterfaceLanguage('de');
    await interfaceLanguageReady(10_000);
    expect(formatDuration(120)).toBe('2 Std.');
    renderSelector(
      {
        start: new Date(2026, 10, 26, 14),
        due: new Date(2026, 10, 26, 16),
        timed: true,
      },
      'due'
    );

    expect(screen.getByRole('option', { name: /^4:00 PM/ }).textContent).toBe(
      '4:00 PM2h'
    );
  });

  it('makes the date a whole day again with Remove time, back on the date menu', () => {
    const { changes } = renderSelector(
      {
        start: new Date(2026, 10, 24),
        due: new Date(2026, 10, 27, 16),
        timed: true,
        wholeDay: 'start',
      },
      'due'
    );

    fireEvent.click(screen.getByRole('button', { name: 'Remove time' }));

    expect(changes).toEqual([
      {
        dates: { start: new Date(2026, 10, 24), due: new Date(2026, 10, 27) },
        changed: ['due'],
      },
    ]);
    expect(search().getAttribute('placeholder')).toBe('Set due date…');
  });

  it('clears only this date and closes', () => {
    const { changes, onClose } = renderSelector(
      {
        start: new Date(2026, 10, 26, 14),
        due: new Date(2026, 10, 27, 16),
        timed: true,
      },
      'start'
    );

    fireEvent.click(screen.getByRole('button', { name: 'Clear date' }));

    expect(changes).toEqual([
      {
        dates: { start: null, due: new Date(2026, 10, 27, 16), timed: true },
        changed: ['start'],
      },
    ]);
    expect(onClose).toHaveBeenCalled();
  });

  it('walks the rows with the arrows, picks with Enter and closes with Escape', () => {
    const { changes, onClose } = renderSelector(
      { start: null, due: null },
      'due'
    );

    fireEvent.keyDown(search(), { key: 'ArrowDown' });
    expect(
      screen
        .getByRole('option', { name: 'Tomorrow' })
        .getAttribute('aria-selected')
    ).toBe('true');
    fireEvent.keyDown(search(), { key: 'ArrowUp' });
    fireEvent.keyDown(search(), { key: 'ArrowUp' });
    expect(
      screen
        .getByRole('option', { name: 'Add time' })
        .getAttribute('aria-selected')
    ).toBe('true');
    fireEvent.keyDown(search(), { key: 'ArrowDown' });
    fireEvent.keyDown(search(), { key: 'Enter' });

    expect(changes.at(-1)?.dates.due).toEqual(
      new Date(2026, 10, 20, 23, 59, 59, 999)
    );
    expect(onClose).toHaveBeenCalledTimes(1);

    fireEvent.keyDown(search(), { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it('gives the date a typed time, and only that date', () => {
    const { changes } = renderSelector(
      { start: new Date(2026, 10, 18), due: null },
      'due'
    );

    fireEvent.input(search(), { target: { value: 'tomorrow 3pm' } });
    fireEvent.keyDown(search(), { key: 'Enter' });

    expect(changes).toEqual([
      {
        dates: {
          start: new Date(2026, 10, 18),
          due: new Date(2026, 10, 21, 15),
          timed: true,
          wholeDay: 'start',
        },
        changed: ['due'],
      },
    ]);
  });

  it('moves the keyboard onto the calendar when it opens from the keyboard', () => {
    renderSelector(
      { start: new Date(2026, 10, 23), due: new Date(2026, 10, 25) },
      'due'
    );

    // Up from the first row wraps to Clear date, then Add time, then Pick a date….
    fireEvent.keyDown(search(), { key: 'ArrowUp' });
    fireEvent.keyDown(search(), { key: 'ArrowUp' });
    fireEvent.keyDown(search(), { key: 'ArrowUp' });
    fireEvent.keyDown(search(), { key: 'Enter' });

    expect(document.activeElement).toBe(day(25));
    expect(search().getAttribute('aria-controls')).toBeNull();
  });

  it("puts the keyboard on the calendar's month when it shows the other date's", () => {
    renderSelector({ start: new Date(2027, 0, 12), due: null }, 'due');

    // Up from the first row wraps to Add time, then Pick a date….
    fireEvent.keyDown(search(), { key: 'ArrowUp' });
    fireEvent.keyDown(search(), { key: 'ArrowUp' });
    fireEvent.keyDown(search(), { key: 'Enter' });

    expect(document.activeElement).toBe(day(12));
  });

  it('keeps typing in the search when the calendar opens from a click', () => {
    renderSelector(
      { start: new Date(2026, 10, 23), due: new Date(2026, 10, 25) },
      'due'
    );
    search().focus();

    fireEvent.click(screen.getByRole('option', { name: 'Pick a date…' }));

    day(25);
    expect(document.activeElement).toBe(search());
  });

  it('returns the keyboard to the times after Change day picks a day', () => {
    renderSelector(
      {
        start: new Date(2026, 10, 23),
        due: new Date(2026, 10, 25, 15),
        timed: true,
        wholeDay: 'start',
      },
      'due'
    );

    fireEvent.click(screen.getByRole('button', { name: /^Change day/ }));
    expect(document.activeElement).toBe(day(25));
    fireEvent.click(day(26));

    expect(document.activeElement).toBe(search());
    expect(search().getAttribute('placeholder')).toBe('Set due time…');
  });

  it('clears the date with Backspace in an empty search and stays open', () => {
    const { changes, onClose } = renderSelector(
      { start: new Date(2026, 10, 23), due: new Date(2026, 10, 27) },
      'due'
    );

    fireEvent.keyDown(search(), { key: 'Backspace' });

    expect(changes).toEqual([
      { dates: { start: new Date(2026, 10, 23), due: null }, changed: ['due'] },
    ]);
    expect(onClose).not.toHaveBeenCalled();
    expect(rows()).not.toContain('Clear date');
  });
  it('keeps the committed date checked while keyboard focus moves to a date action', () => {
    render(() => (
      <PropertyDateSelector
        property={{ displayName: 'Due date' }}
        selectedDate={new Date(2026, 10, 20)}
        onSelectDate={() => {}}
      />
    ));
    const input = screen.getByRole('combobox');
    input.focus();
    expect(screen.getAllByRole('option', { selected: true })).toHaveLength(1);
    fireEvent.keyDown(input, { key: 'ArrowUp' });
    expect(screen.getAllByRole('option', { selected: true })).toHaveLength(1);
    const activeId = input.getAttribute('aria-activedescendant');
    expect(
      activeId && document.getElementById(activeId)?.textContent
    ).toContain('Clear date');
  });

  it('prepends and selects a current date that is absent from the default options', () => {
    const selected = new Date(2026, 0, 1, 15, 30);
    const onSelectDate = vi.fn();
    render(() => (
      <PropertyDateSelector
        property={{ displayName: 'Due date' }}
        selectedDate={selected}
        onSelectDate={onSelectDate}
      />
    ));
    const options = screen.getAllByRole('option');
    expect(options[0].getAttribute('aria-selected')).toBe('true');
    const input = screen.getByRole('combobox');
    input.focus();
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onSelectDate).toHaveBeenCalledWith(selected);
  });
});
