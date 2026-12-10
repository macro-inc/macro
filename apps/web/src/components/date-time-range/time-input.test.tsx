import { installTimeInputResizeObserver } from '@app/components/date-time-range/test-support';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal, Show } from 'solid-js';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { DesktopCalendarTime } from './DesktopCalendarTime';
import { PhoneClockWheels } from './PhoneClockControls';
import { TimeInput } from './time-input';
import {
  dayTimeOptions,
  endTimeOptions,
  type TimeOption,
} from './time-options';
import { moveTimedRange } from './time-range';

beforeAll(() => {
  installTimeInputResizeObserver();
  Element.prototype.scrollIntoView = vi.fn();
});

afterEach(cleanup);

function renderTime(initial: string, options?: TimeOption[]) {
  const onChange = vi.fn<(option: TimeOption) => void>();
  render(() => {
    const [value, setValue] = createSignal(initial);
    return (
      <>
        <TimeInput
          id="start-time"
          label="Start time"
          value={value()}
          options={options}
          onChange={(option) => {
            onChange(option);
            setValue(option.value);
          }}
        />
        <button type="button">Elsewhere</button>
      </>
    );
  });
  const field = screen.getByRole<HTMLInputElement>('combobox', {
    name: 'Start time',
  });
  return { field, onChange };
}

describe('TimeInput', () => {
  it('updates the clock display without changing the selected local time', async () => {
    const onChange = vi.fn();
    const [timeFormat, setTimeFormat] = createSignal<'12-hour' | '24-hour'>(
      '24-hour'
    );
    render(() => (
      <TimeInput
        id="preference-time"
        label="Time format example"
        value="15:30"
        timeFormat={timeFormat()}
        onChange={onChange}
      />
    ));
    const field = screen.getByRole<HTMLInputElement>('combobox');
    expect(field.value).toBe('15:30');
    setTimeFormat('12-hour');
    expect(field.value).toBe('3:30pm');
    await userEvent.click(field);
    expect(
      screen
        .getByRole('option', { name: '3:30pm' })
        .getAttribute('aria-selected')
    ).toBe('true');
    expect(onChange).not.toHaveBeenCalled();
  });
  it('fills in the time being typed and commits it on Enter', async () => {
    const { field, onChange } = renderTime('09:00');
    expect(field.value).toBe('9:00 AM');

    await userEvent.click(field);
    expect(field.getAttribute('aria-expanded')).toBe('true');
    await userEvent.keyboard('4');
    expect(field.value).toBe('4:00 AM');
    expect(field.value.slice(field.selectionStart ?? 0)).toBe(':00 AM');
    expect(screen.getByRole('option', { name: '4:00 AM' }).id).toBe(
      field.getAttribute('aria-activedescendant')
    );

    // Typing over the filled-in part keeps reading what was typed.
    await userEvent.keyboard('p{Enter}');
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ value: '16:00' })
    );
    expect(field.value).toBe('4:00 PM');
    expect(field.getAttribute('aria-expanded')).toBe('false');
  });

  it('commits a time no option lists, exactly as typed', async () => {
    const { field, onChange } = renderTime('09:00');
    await userEvent.click(field);
    await userEvent.keyboard('1307');
    await userEvent.click(screen.getByRole('button', { name: 'Elsewhere' }));
    expect(onChange).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ value: '13:07' })
    );
    expect(field.value).toBe('1:07 PM');
  });

  it('puts the old time back on Escape or when the entry is no time', async () => {
    const { field, onChange } = renderTime('09:00');
    await userEvent.click(field);
    await userEvent.keyboard('5p{Escape}');
    expect(field.value).toBe('9:00 AM');

    await userEvent.keyboard('soon');
    await userEvent.click(screen.getByRole('button', { name: 'Elsewhere' }));
    expect(field.value).toBe('9:00 AM');
    expect(onChange).not.toHaveBeenCalled();
  });

  it('moves through the list with the arrow keys', async () => {
    const { field, onChange } = renderTime('09:00');
    await userEvent.click(field);
    await userEvent.keyboard('{ArrowDown}{ArrowDown}{Enter}');
    expect(onChange).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ value: '09:30' })
    );
  });

  it('leaves the time alone when the pointer only passed over the list', async () => {
    const { field, onChange } = renderTime('09:00');
    await userEvent.click(field);
    await userEvent.hover(screen.getByRole('option', { name: '11:00 AM' }));
    await userEvent.click(screen.getByRole('button', { name: 'Elsewhere' }));
    expect(onChange).not.toHaveBeenCalled();
    expect(field.value).toBe('9:00 AM');
  });

  it('takes an end soonest after its start, with the length it makes', async () => {
    const { field, onChange } = renderTime('21:00', endTimeOptions('20:00'));
    await userEvent.click(field);
    expect(
      screen
        .getByRole('option', { name: /^9:00 PM/ })
        .getAttribute('aria-selected')
    ).toBe('true');
    await userEvent.keyboard('7{Enter}');
    expect(onChange).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ value: '07:00', dayOffset: 1, detail: '11h' })
    );
  });

  it('commits naturally typed 12-hour entries and repairs completed suffix on Enter', async () => {
    const onChange = vi.fn<(option: TimeOption) => void>();
    render(() => {
      const [value, setValue] = createSignal('12:30');
      return (
        <>
          <TimeInput
            id="start-12h"
            label="Start time"
            value={value()}
            timeFormat="12-hour"
            onChange={(option) => {
              onChange(option);
              setValue(option.value);
            }}
          />
          <button type="button">Elsewhere</button>
        </>
      );
    });
    const field = screen.getByRole<HTMLInputElement>('combobox', {
      name: 'Start time',
    });

    await userEvent.click(field);
    await userEvent.keyboard('3:30a{Enter}');
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ value: '03:30' })
    );
    expect(field.value).toBe('3:30am');

    await userEvent.click(screen.getByRole('button', { name: 'Elsewhere' }));
    await userEvent.click(field);
    await userEvent.keyboard('3p{Backspace}{Enter}');
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ value: '03:00' })
    );
    expect(field.value).toBe('3:00am');
  });
});

describe('shared calendar time controls', () => {
  it('commits naturally typed start times in 12-hour mode from AM or PM on Enter and Tab', async () => {
    const cases: Array<[typed: string, expected: string, shown: string]> = [
      ['3pm', '15:00', '3:00'],
      ['3 pm', '15:00', '3:00'],
      ['3p', '15:00', '3:00'],
      ['3PM', '15:00', '3:00'],
      ['3:30pm', '15:30', '3:30'],
      ['3:30 pm', '15:30', '3:30'],
      ['11am', '11:00', '11:00'],
      ['12pm', '12:00', '12:00'],
      ['12am', '00:00', '12:00'],
      ['15:00', '15:00', '3:00'],
    ];

    for (const initial of ['12:30', '09:00'] as const) {
      const initialCases: Array<
        [typed: string, expected: string, shown: string]
      > = [...cases, ['3', initial === '12:30' ? '15:00' : '03:00', '3:00']];
      for (const [typed, expected, shown] of initialCases) {
        for (const commitKey of ['Enter', 'Tab'] as const) {
          const onChange = vi.fn<(option: TimeOption) => void>();
          render(() => {
            const [value, setValue] = createSignal<string>(initial);
            const [open, setOpen] = createSignal(false);
            return (
              <>
                <DesktopCalendarTime
                  label="Start time"
                  value={value()}
                  format="12-hour"
                  options={dayTimeOptions('12-hour')}
                  open={open()}
                  onOpen={() => setOpen(true)}
                  onClose={() => setOpen(false)}
                  onChange={(option) => {
                    onChange(option);
                    setValue(option.value);
                  }}
                />
                <button type="button">Next</button>
              </>
            );
          });

          const field = screen.getByRole<HTMLInputElement>('combobox', {
            name: 'Start time',
          });
          await userEvent.click(field);
          await userEvent.keyboard(typed);
          expect(field.value).toBe(typed);
          if (commitKey === 'Tab') {
            await userEvent.tab();
          } else {
            await userEvent.keyboard('{Enter}');
          }
          expect(onChange).toHaveBeenCalledExactlyOnceWith(
            expect.objectContaining({ value: expected, dayOffset: 0 })
          );
          expect(field.value).toBe(shown);
          cleanup();
        }
      }
    }
  });

  it('commits naturally typed end times with their durations and moves end with start on Tab', async () => {
    const startChange = vi.fn<(option: TimeOption) => void>();
    const endChange = vi.fn<(option: TimeOption) => void>();
    render(() => {
      const [range, setRange] = createSignal({
        start: '2026-12-09T12:30',
        end: '2026-12-09T13:00',
        allDay: false,
      });
      const [active, setActive] = createSignal<'start' | 'end' | undefined>();
      let resetActive: (() => void) | undefined;
      const openPicker = (picker: 'start' | 'end', reset: () => void) => {
        if (active() !== picker) resetActive?.();
        resetActive = reset;
        setActive(picker);
      };
      const startTime = () => range().start.slice(11, 16);
      const endTime = () => range().end.slice(11, 16);
      return (
        <>
          <DesktopCalendarTime
            label="Start time"
            value={startTime()}
            format="12-hour"
            options={dayTimeOptions('12-hour')}
            open={active() === 'start'}
            onOpen={(reset) => openPicker('start', reset)}
            onClose={() => {
              if (active() === 'start') {
                resetActive = undefined;
                setActive(undefined);
              }
            }}
            onChange={(option) => {
              startChange(option);
              setRange((current) =>
                moveTimedRange(
                  current,
                  `${current.start.slice(0, 10)}T${option.value}`
                )
              );
            }}
          />
          <DesktopCalendarTime
            label="End time"
            value={endTime()}
            format="12-hour"
            options={endTimeOptions(startTime(), '12-hour')}
            open={active() === 'end'}
            onOpen={(reset) => openPicker('end', reset)}
            onClose={() => {
              if (active() === 'end') {
                resetActive = undefined;
                setActive(undefined);
              }
            }}
            onChange={(option) => {
              endChange(option);
              setRange((current) => ({
                ...current,
                end: `${current.start.slice(0, 10)}T${option.value}`,
              }));
            }}
          />
          <button type="button">Next</button>
        </>
      );
    });

    const startField = screen.getByRole<HTMLInputElement>('combobox', {
      name: 'Start time',
    });
    const endField = screen.getByRole<HTMLInputElement>('combobox', {
      name: 'End time',
    });
    await userEvent.click(startField);
    await userEvent.keyboard('3pm');
    await userEvent.tab();

    expect(startChange).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ value: '15:00' })
    );
    expect(startField.value).toBe('3:00');
    expect(endField.value).toBe('3:30');
    expect(document.activeElement).toBe(endField);

    await userEvent.keyboard('4:30 pm{Enter}');
    expect(endChange).toHaveBeenLastCalledWith(
      expect.objectContaining({
        value: '16:30',
        dayOffset: 0,
        detail: '1h 30min',
      })
    );
    expect(endField.value).toBe('4:30');
  });

  it('infers bare-hour meridiem from the current start half of day and uses noon in daytime', async () => {
    const cases: Array<{
      initial: string;
      typed: string;
      hint: string;
      expected: string;
    }> = [
      { initial: '14:00', typed: '3', hint: 'pm', expected: '15:00' },
      { initial: '14:00', typed: '9', hint: 'pm', expected: '21:00' },
      { initial: '14:00', typed: '12', hint: 'pm', expected: '12:00' },
      { initial: '14:00', typed: '3:10', hint: 'pm', expected: '15:10' },
      { initial: '09:00', typed: '3', hint: 'am', expected: '03:00' },
      { initial: '09:00', typed: '12', hint: 'pm', expected: '12:00' },
      { initial: '00:30', typed: '12', hint: 'am', expected: '00:00' },
      { initial: '05:30', typed: '12', hint: 'am', expected: '00:00' },
      { initial: '06:00', typed: '12', hint: 'pm', expected: '12:00' },
    ];

    for (const entry of cases) {
      const onChange = vi.fn<(option: TimeOption) => void>();
      const { container } = render(() => {
        const [value, setValue] = createSignal(entry.initial);
        const [open, setOpen] = createSignal(false);
        return (
          <DesktopCalendarTime
            label="Start time"
            value={value()}
            format="12-hour"
            options={dayTimeOptions('12-hour')}
            open={open()}
            onOpen={() => setOpen(true)}
            onClose={() => setOpen(false)}
            onChange={(option) => {
              onChange(option);
              setValue(option.value);
            }}
          />
        );
      });

      const field = screen.getByRole<HTMLInputElement>('combobox', {
        name: 'Start time',
      });
      await userEvent.click(field);
      await userEvent.keyboard(entry.typed);
      expect(field.value).toBe(entry.typed);
      expect(container.textContent).toContain(entry.hint);
      await userEvent.keyboard('{Enter}');
      expect(onChange).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({ value: entry.expected, dayOffset: 0 })
      );
      cleanup();
    }
  });

  it('keeps Tab focus on the end time when committing a start time hides the end date control', async () => {
    render(() => {
      const [range, setRange] = createSignal({
        start: '2026-12-09T23:00',
        end: '2026-12-10T01:30',
        allDay: false,
      });
      const [active, setActive] = createSignal<'start' | 'end' | undefined>();
      let resetActive: (() => void) | undefined;
      const openPicker = (picker: 'start' | 'end', reset: () => void) => {
        if (active() !== picker) resetActive?.();
        resetActive = reset;
        setActive(picker);
      };
      const differentDay = () =>
        range().start.slice(0, 10) !== range().end.slice(0, 10);
      const startTime = () => range().start.slice(11, 16);
      const endTime = () => range().end.slice(11, 16);
      return (
        <>
          <DesktopCalendarTime
            label="Start time"
            value={startTime()}
            format="12-hour"
            options={dayTimeOptions('12-hour')}
            open={active() === 'start'}
            onOpen={(reset) => openPicker('start', reset)}
            onClose={() => {
              if (active() === 'start') {
                resetActive = undefined;
                setActive(undefined);
              }
            }}
            onChange={(option) => {
              setRange((current) =>
                moveTimedRange(
                  current,
                  `${current.start.slice(0, 10)}T${option.value}`
                )
              );
            }}
          />
          <Show when={differentDay()}>
            <button type="button">End date</button>
          </Show>
          <DesktopCalendarTime
            label="End time"
            value={endTime()}
            format="12-hour"
            options={endTimeOptions(startTime(), '12-hour')}
            open={active() === 'end'}
            onOpen={(reset) => openPicker('end', reset)}
            onClose={() => {
              if (active() === 'end') {
                resetActive = undefined;
                setActive(undefined);
              }
            }}
            onChange={(option) => {
              setRange((current) => ({
                ...current,
                end: `${current.start.slice(0, 10)}T${option.value}`,
              }));
            }}
          />
        </>
      );
    });

    const startField = screen.getByRole<HTMLInputElement>('combobox', {
      name: 'Start time',
    });
    const endField = screen.getByRole<HTMLInputElement>('combobox', {
      name: 'End time',
    });
    expect(screen.getByRole('button', { name: 'End date' })).toBeDefined();

    await userEvent.click(startField);
    await userEvent.keyboard('9am');
    await userEvent.tab();

    expect(startField.value).toBe('9:00');
    expect(endField.value).toBe('11:30');
    expect(screen.queryByRole('button', { name: 'End date' })).toBeNull();
    expect(document.activeElement).toBe(endField);

    // Move back across midnight, then Shift+Tab from End time after bringing
    // the end back onto the same day.
    await userEvent.click(startField);
    await userEvent.keyboard('11pm{Enter}');
    expect(screen.getByRole('button', { name: 'End date' })).toBeDefined();

    await userEvent.click(endField);
    await userEvent.keyboard('11:30pm');
    await userEvent.tab({ shift: true });

    expect(endField.value).toBe('11:30');
    expect(screen.queryByRole('button', { name: 'End date' })).toBeNull();
    expect(document.activeElement).toBe(startField);
  });

  it('commits naturally typed end times from AM and PM starts with expected day offset and duration', async () => {
    const endCases: Array<{
      start: string;
      initialEnd: string;
      typed: string;
      value: string;
      dayOffset: number;
      detail: string;
    }> = [
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '3pm',
        value: '15:00',
        dayOffset: 0,
        detail: '2h 30min',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '3 pm',
        value: '15:00',
        dayOffset: 0,
        detail: '2h 30min',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '3p',
        value: '15:00',
        dayOffset: 0,
        detail: '2h 30min',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '3PM',
        value: '15:00',
        dayOffset: 0,
        detail: '2h 30min',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '3:30pm',
        value: '15:30',
        dayOffset: 0,
        detail: '3h',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '3:30 pm',
        value: '15:30',
        dayOffset: 0,
        detail: '3h',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '11am',
        value: '11:00',
        dayOffset: 1,
        detail: '22h 30min',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '12pm',
        value: '12:00',
        dayOffset: 1,
        detail: '23h 30min',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '12am',
        value: '00:00',
        dayOffset: 1,
        detail: '11h 30min',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '15:00',
        value: '15:00',
        dayOffset: 0,
        detail: '2h 30min',
      },
      {
        start: '12:30',
        initialEnd: '13:00',
        typed: '3',
        value: '15:00',
        dayOffset: 0,
        detail: '2h 30min',
      },
      {
        start: '09:00',
        initialEnd: '09:30',
        typed: '3pm',
        value: '15:00',
        dayOffset: 0,
        detail: '6h',
      },
      {
        start: '09:00',
        initialEnd: '09:30',
        typed: '11am',
        value: '11:00',
        dayOffset: 0,
        detail: '2h',
      },
      {
        start: '09:00',
        initialEnd: '09:30',
        typed: '12pm',
        value: '12:00',
        dayOffset: 0,
        detail: '3h',
      },
      {
        start: '09:00',
        initialEnd: '09:30',
        typed: '12am',
        value: '00:00',
        dayOffset: 1,
        detail: '15h',
      },
      {
        start: '09:00',
        initialEnd: '09:30',
        typed: '3',
        value: '15:00',
        dayOffset: 0,
        detail: '6h',
      },
    ];

    for (const entry of endCases) {
      const onChange = vi.fn<(option: TimeOption) => void>();
      render(() => {
        const [value, setValue] = createSignal(entry.initialEnd);
        const [open, setOpen] = createSignal(false);
        return (
          <DesktopCalendarTime
            label="End time"
            value={value()}
            format="12-hour"
            options={endTimeOptions(entry.start, '12-hour')}
            open={open()}
            onOpen={() => setOpen(true)}
            onClose={() => setOpen(false)}
            onChange={(option) => {
              onChange(option);
              setValue(option.value);
            }}
          />
        );
      });
      const field = screen.getByRole<HTMLInputElement>('combobox', {
        name: 'End time',
      });
      await userEvent.click(field);
      await userEvent.keyboard(`${entry.typed}{Enter}`);
      expect(onChange).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          value: entry.value,
          dayOffset: entry.dayOffset,
          detail: entry.detail,
        })
      );
      cleanup();
    }
  });

  it('switches meridiem on the same hour, edits via backspace, and reverts on Escape', async () => {
    const onChange = vi.fn<(option: TimeOption) => void>();
    render(() => {
      const [value, setValue] = createSignal('03:00');
      const [open, setOpen] = createSignal(false);
      return (
        <>
          <DesktopCalendarTime
            label="Start time"
            value={value()}
            format="12-hour"
            options={dayTimeOptions('12-hour')}
            open={open()}
            onOpen={() => setOpen(true)}
            onClose={() => setOpen(false)}
            onChange={(option) => {
              onChange(option);
              setValue(option.value);
            }}
          />
          <button type="button">Elsewhere</button>
        </>
      );
    });
    const field = screen.getByRole<HTMLInputElement>('combobox', {
      name: 'Start time',
    });
    const elsewhere = screen.getByRole('button', { name: 'Elsewhere' });

    await userEvent.click(field);
    await userEvent.keyboard('3pm{Enter}');
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ value: '15:00' })
    );
    expect(field.value).toBe('3:00');

    await userEvent.click(elsewhere);
    await userEvent.click(field);
    await userEvent.keyboard('3pm{Backspace}{Backspace}am{Enter}');
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ value: '03:00' })
    );
    expect(field.value).toBe('3:00');

    onChange.mockClear();
    await userEvent.click(elsewhere);
    await userEvent.click(field);
    await userEvent.keyboard('3pm{Escape}');
    expect(onChange).not.toHaveBeenCalled();
    expect(field.value).toBe('3:00');
  });

  it('discards escaped desktop edits and preserves next-day option commits', async () => {
    const onChange = vi.fn<(option: TimeOption) => void>();
    render(() => {
      const [value, setValue] = createSignal('21:00');
      const [open, setOpen] = createSignal(false);
      return (
        <>
          <DesktopCalendarTime
            label="End time"
            value={value()}
            format="24-hour"
            options={endTimeOptions('20:00', '24-hour')}
            open={open()}
            onOpen={() => setOpen(true)}
            onClose={() => setOpen(false)}
            onChange={(option) => {
              onChange(option);
              setValue(option.value);
            }}
          />
          <button type="button">Elsewhere</button>
        </>
      );
    });
    const field = screen.getByRole<HTMLInputElement>('combobox', {
      name: 'End time',
    });
    await userEvent.click(field);
    const activeId = field.getAttribute('aria-activedescendant');
    expect(
      activeId && document.getElementById(activeId)?.getAttribute('role')
    ).toBe('option');
    await userEvent.keyboard('7{Escape}');
    expect(onChange).not.toHaveBeenCalled();
    expect(field.value).toBe('21:00');
    await userEvent.click(screen.getByRole('button', { name: 'Elsewhere' }));
    await userEvent.click(field);
    expect(field.value).toBe('21:00');
    await userEvent.keyboard('7{Enter}');
    expect(onChange).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        value: '07:00',
        dayOffset: 1,
        detail: '11h',
      })
    );
  });

  it('retains off-step minutes and constrains phone choices to the supported clock range', () => {
    const onChange = vi.fn<(time: string) => void>();
    render(() => {
      const [value, setValue] = createSignal('09:07');
      return (
        <PhoneClockWheels
          label="Start time"
          value={value()}
          format="24-hour"
          minMinutes={360}
          maxMinutes={720}
          onChange={(time) => {
            onChange(time);
            setValue(time);
          }}
        />
      );
    });
    const hour = screen.getByRole('spinbutton', { name: 'Hour' });
    const minute = screen.getByRole('spinbutton', { name: 'Minute' });
    expect(minute.getAttribute('aria-valuetext')).toBe('07');
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.keyDown(hour, { key: 'Home' });
    expect(onChange).toHaveBeenLastCalledWith('06:07');
    fireEvent.keyDown(hour, { key: 'End' });
    expect(onChange).toHaveBeenLastCalledWith('12:00');
    expect(hour.getAttribute('aria-valuetext')).toBe('12');
    expect(minute.getAttribute('aria-valuetext')).toBe('00');
    onChange.mockClear();
    fireEvent.keyDown(minute, { key: 'ArrowUp' });
    expect(onChange).not.toHaveBeenCalled();
  });

  it('keeps unbounded event wheels cycling across midnight', () => {
    const onChange = vi.fn<(time: string) => void>();
    render(() => {
      const [value, setValue] = createSignal('23:55');
      return (
        <PhoneClockWheels
          label="Event time"
          value={value()}
          format="12-hour"
          onChange={(time) => {
            onChange(time);
            setValue(time);
          }}
        />
      );
    });
    fireEvent.keyDown(screen.getByRole('spinbutton', { name: 'Hour' }), {
      key: 'ArrowUp',
    });
    expect(onChange).toHaveBeenLastCalledWith('00:55');
    expect(
      screen
        .getByRole('spinbutton', { name: 'AM or PM' })
        .getAttribute('aria-valuetext')
    ).toMatch(/^am$/i);
  });
});
