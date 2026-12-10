import { expect, it } from 'vitest';
import {
  calendarColorHex,
  calendarEventColorStyle,
  GOOGLE_EVENT_COLORS,
  GOOGLE_MODERN_CALENDAR_COLORS,
  googleEventColor,
  normalizeCalendarHex,
  parseCalendarColor,
  providerCalendarColor,
} from './calendar-color';

it.each([
  '#ff0000',
  '#00ff00',
  '#0000ff',
  '#000000',
  '#ffffff',
  '#888888',
  '#edc35a',
  '#123456',
])('preserves %s when opening and saving the picker', (hex) => {
  expect(calendarColorHex(parseCalendarColor(hex))).toBe(hex);
});

it('accepts shorthand and pasted hex values but rejects invalid or transparent colors', () => {
  expect(normalizeCalendarHex(' #AbC ')).toBe('#aabbcc');
  expect(normalizeCalendarHex('F49259')).toBe('#f49259');
  for (const value of ['invalid', '#12345', '#12345678', '', 'rgb(1,2,3)']) {
    expect(normalizeCalendarHex(value)).toBeUndefined();
  }
});

it('resolves the computed RGB color used by inherited calendar colors', () => {
  expect(calendarColorHex(parseCalendarColor('rgb(117, 183, 229)'))).toBe(
    '#75b7e5'
  );
});

it('resolves the 11 Google modern event colors and ignores unknown colorIds', () => {
  expect(Object.keys(GOOGLE_EVENT_COLORS)).toHaveLength(11);
  expect(googleEventColor('1')).toBe('#7986cb');
  expect(googleEventColor('6')).toBe('#f4511e');
  expect(googleEventColor('7')).toBe('#039be5');
  expect(googleEventColor('8')).toBe('#616161');
  expect(googleEventColor('11')).toBe('#d50000');
  expect(googleEventColor('99')).toBeUndefined();
  expect(googleEventColor(null)).toBeUndefined();
});

it('maps Google classic calendar colors to modern colors while leaving custom and Outlook colors intact', () => {
  expect(Object.keys(GOOGLE_MODERN_CALENDAR_COLORS)).toHaveLength(24);
  expect(providerCalendarColor('google', '#9fe1e7')).toBe('#039be5');
  expect(providerCalendarColor('google', '#C2C2C2')).toBe('#616161');
  expect(providerCalendarColor('google', '#f83a22')).toBe('#d50000');
  expect(providerCalendarColor('google', '#1a237e')).toBe('#1a237e');
  expect(providerCalendarColor('outlook', '#9fe1e7')).toBe('#9fe1e7');
  expect(providerCalendarColor('google', null)).toBeUndefined();
});

it("fills an event with its own color over a picked or provider calendar color, and fills Google's modern palette directly", () => {
  expect(
    calendarEventColorStyle(
      { color: '#5c8aee', hasPickedColor: true, provider: 'google' },
      '#616161'
    )
  ).toEqual({
    '--event-calendar-color': '#616161',
    '--event-calendar-picked-color': '#616161',
  });
  expect(
    calendarEventColorStyle({
      color: '#039be5',
      hasPickedColor: false,
      provider: 'google',
    })
  ).toEqual({
    '--event-calendar-color': '#039be5',
    '--event-calendar-picked-color': '#039be5',
  });
  expect(
    calendarEventColorStyle({
      color: '#9fe1e7',
      hasPickedColor: false,
      provider: 'outlook',
    })
  ).toEqual({
    '--event-calendar-color': '#9fe1e7',
    '--event-calendar-picked-color': undefined,
  });
});
