/**
 * Artifacts on a person's Home, as widgets: how tall each shows, when its
 * measured height is worth saving, when a page that hasn't loaded counts as
 * failed, and moving one in the order. The settings themselves are an
 * embed's (`embed-settings.ts`), kept on the server per person.
 */

import { EMBED_MIN_HEIGHT, fitEmbedHeight } from './embed-height';
import type { EmbedProps, EmbedPropValue } from './embed-settings';

/** The tallest a widget shows on desktop Home; taller content scrolls inside. */
export const DESKTOP_WIDGET_MAX_HEIGHT = 480;

/**
 * The tallest a widget shows on touch Home, where the Notifications list
 * must stay in reach below the widgets.
 */
export const TOUCH_WIDGET_MAX_HEIGHT = 240;

/**
 * How long a widget's page has to report ready before Home collapses it to
 * its failure line: a page that never loads must not hold its slot.
 */
export const WIDGET_READY_TIMEOUT_MS = 8000;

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

/**
 * The order with `documentId` moved `delta` places (−1 up, 1 down), or
 * `undefined` when it can't move that way.
 */
export function moveWidget(
  order: readonly string[],
  documentId: string,
  delta: -1 | 1
): string[] | undefined {
  const from = order.indexOf(documentId);
  const to = from + delta;
  if (from < 0 || to < 0 || to >= order.length) return undefined;

  const next = [...order];
  next.splice(from, 1);
  next.splice(to, 0, documentId);
  return next;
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
