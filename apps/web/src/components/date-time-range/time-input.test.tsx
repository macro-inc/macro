import { installTimeInputResizeObserver } from '@app/components/date-time-range/test-support';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { DesktopCalendarTime } from './DesktopCalendarTime';
import { PhoneClockWheels } from './PhoneClockControls';
import { TimeInput } from './time-input';
import { endTimeOptions, type TimeOption } from './time-options';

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
});

describe('shared calendar time controls', () => {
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
