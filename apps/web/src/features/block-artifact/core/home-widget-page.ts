/**
 * An artifact's page as a Home widget: how tall it shows, when its measured
 * height is worth saving, and its stored props as an embed's. The settings
 * themselves are an embed's (`embed-settings.ts`), kept on the server per
 * person.
 */

import { EMBED_MIN_HEIGHT, fitEmbedHeight } from './embed-height';
import type { EmbedProps, EmbedPropValue } from './embed-settings';

/**
 * A measured height closer than this to the saved one is not saved again, so
 * a page whose content jitters by a pixel or two doesn't write on every load.
 */
const SAVED_HEIGHT_TOLERANCE = 8;

/**
 * The slot a widget takes: the page's measured height while it runs, else
 * the height measured last time, so the slot is reserved while it loads.
 */
export function widgetHeight(
  measured: number | undefined,
  saved: number | null | undefined,
  max: number
): number {
  return fitEmbedHeight(measured ?? saved ?? undefined, max);
}

/** Whether a measured content height should replace the saved one. */
export function shouldSaveHeight(
  saved: number | null | undefined,
  measured: number
): boolean {
  if (!Number.isFinite(measured) || measured < EMBED_MIN_HEIGHT) return false;
  const height = Math.ceil(measured);
  if (saved === null || saved === undefined) return true;
  return Math.abs(saved - height) >= SAVED_HEIGHT_TOLERANCE;
}

function isPropValue(value: unknown): value is EmbedPropValue {
  if (typeof value === 'number') return Number.isFinite(value);
  return typeof value === 'string' || typeof value === 'boolean';
}

/**
 * A widget's stored props as an embed's: name to string, number or boolean.
 * The server holds them to that shape; anything else is left out.
 */
export function widgetProps(
  stored: Readonly<Record<string, unknown>> | null | undefined
): EmbedProps {
  const props: Record<string, EmbedPropValue> = {};
  for (const [name, value] of Object.entries(stored ?? {})) {
    if (isPropValue(value)) props[name] = value;
  }
  return props;
}
