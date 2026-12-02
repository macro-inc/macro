import { describe, expect, it, vi } from 'vitest';
import { createMonthWheelPicker } from './create-month-wheel-picker';

describe('month wheel picker', () => {
  it('keeps the shown date’s week of the month in Week view', () => {
    const onSelect = vi.fn<(date: Date) => void>();
    const picker = createMonthWheelPicker(
      new Date(2026, 11, 16),
      onSelect,
      true
    );
    picker.selectMonth(1);
    expect(onSelect).toHaveBeenLastCalledWith(new Date(2026, 1, 15));
  });

  it('starts the first week of the next month from a week that began the month before', () => {
    const onSelect = vi.fn<(date: Date) => void>();
    const picker = createMonthWheelPicker(
      new Date(2026, 11, 2),
      onSelect,
      true
    );
    picker.selectYear(2027);
    expect(onSelect).toHaveBeenLastCalledWith(new Date(2027, 11, 1));
  });

  it('goes to the first of the month outside Week view', () => {
    const onSelect = vi.fn<(date: Date) => void>();
    const picker = createMonthWheelPicker(new Date(2026, 11, 16), onSelect);
    picker.selectMonth(1);
    expect(onSelect).toHaveBeenLastCalledWith(new Date(2026, 1, 1));
  });
});
