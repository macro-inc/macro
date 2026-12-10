import Color from 'colorjs.io';
import type { CalendarSource } from '../types';

export type CalendarColor = {
  hue: number;
  saturation: number;
  brightness: number;
};

/** The picker uses HSV so the field maps directly to saturation and brightness. */
export function parseCalendarColor(value: string): CalendarColor {
  const [h, s, l] = new Color(value).to('hsl').coords;
  const lightness = l / 100;
  const brightness = lightness + (s / 100) * Math.min(lightness, 1 - lightness);
  return {
    hue: Number.isFinite(h) ? h : 0,
    saturation: brightness === 0 ? 0 : 2 * (1 - lightness / brightness),
    brightness,
  };
}

export function calendarColorHex(color: CalendarColor): string {
  const lightness = color.brightness * (1 - color.saturation / 2);
  const saturation =
    lightness === 0 || lightness === 1
      ? 0
      : (color.brightness - lightness) / Math.min(lightness, 1 - lightness);
  return new Color('hsl', [color.hue, saturation * 100, lightness * 100])
    .to('srgb')
    .toString({ format: 'hex', collapse: false });
}

export function normalizeCalendarHex(value: string): string | undefined {
  const hex = value.trim().replace(/^#/, '');
  if (!/^(?:[\da-f]{3}|[\da-f]{6})$/i.test(hex)) return;
  return `#${hex.length === 3 ? [...hex].map((c) => c + c).join('') : hex}`.toLowerCase();
}

/**
 * Google Calendar's 11 modern event colors, keyed by `events.colorId`. Unknown
 * identifiers fall back to the calendar's color.
 */
export const GOOGLE_EVENT_COLORS: Readonly<Record<string, string>> = {
  '1': '#7986cb', // Lavender
  '2': '#33b679', // Sage
  '3': '#8e24aa', // Grape
  '4': '#e67c73', // Flamingo
  '5': '#f6bf26', // Banana
  '6': '#f4511e', // Tangerine
  '7': '#039be5', // Peacock
  '8': '#616161', // Graphite
  '9': '#3f51b5', // Blueberry
  '10': '#0b8043', // Basil
  '11': '#d50000', // Tomato
};

/**
 * Google Calendar's 24 classic `calendarList.backgroundColor` values mapped to
 * the modern palette Google Calendar draws by default. Custom hex colors are
 * absent from this table and stay as returned.
 */
export const GOOGLE_MODERN_CALENDAR_COLORS: Readonly<Record<string, string>> = {
  '#ac725e': '#795548', // Cocoa
  '#d06b64': '#e67c73', // Flamingo
  '#f83a22': '#d50000', // Tomato
  '#fa573c': '#f4511e', // Tangerine
  '#ff7537': '#ef6c00', // Pumpkin
  '#ffad46': '#f09300', // Mango
  '#42d692': '#009688', // Eucalyptus
  '#16a765': '#0b8043', // Basil
  '#7bd148': '#7cb342', // Pistachio
  '#b3dc6c': '#c0ca33', // Avocado
  '#fbe983': '#e4c441', // Citron
  '#fad165': '#f6bf26', // Banana
  '#92e1c0': '#33b679', // Sage
  '#9fe1e7': '#039be5', // Peacock
  '#9fc6e7': '#4285f4', // Cobalt
  '#4986e7': '#3f51b5', // Blueberry
  '#9a9cff': '#7986cb', // Lavender
  '#b99aff': '#b39ddb', // Wisteria
  '#c2c2c2': '#616161', // Graphite
  '#cabdbf': '#a79b8e', // Birch
  '#cca6ac': '#ad1457', // Radicchio
  '#f691b2': '#d81b60', // Cherry Blossom
  '#cd74e6': '#8e24aa', // Grape
  '#a47ae2': '#9e69af', // Amethyst
};

/** Resolves a Google event `colorId` (`"1"`–`"11"`) to its modern hex color. */
export function googleEventColor(
  colorId: string | null | undefined
): string | undefined {
  return colorId ? GOOGLE_EVENT_COLORS[colorId.trim()] : undefined;
}

/**
 * Resolves a provider calendar's color for display: Google's classic palette
 * maps to Google Calendar's modern colors, while custom hexes and other
 * providers pass through unchanged.
 */
export function providerCalendarColor(
  provider: CalendarSource['provider'],
  color: string | null | undefined
): string | undefined {
  if (!color) return undefined;
  if (provider !== 'google') return color;
  return GOOGLE_MODERN_CALENDAR_COLORS[color.trim().toLowerCase()] ?? color;
}

/**
 * The CSS custom properties that color an event of `calendar`. An event's own
 * color wins over its calendar's; picked colors and Google's modern palette
 * fill the chip directly with contrast-matched text ink, while unpicked
 * non-Google provider colors keep the stylesheet's evened-out fill.
 */
export function calendarEventColorStyle(
  calendar: Pick<CalendarSource, 'color' | 'hasPickedColor' | 'provider'>,
  eventColor?: string
): Record<string, string | undefined> {
  const color = eventColor ?? calendar.color;
  const fillAsIs =
    Boolean(eventColor) ||
    Boolean(calendar.hasPickedColor) ||
    calendar.provider === 'google';
  return {
    '--event-calendar-color': color,
    '--event-calendar-picked-color': fillAsIs ? color : undefined,
  };
}
