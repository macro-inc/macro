import { createSignal } from 'solid-js';
import { z } from 'zod';

const STORAGE_KEY = 'macro:agent-updates:dismissed';
/** Ids are per request or per stall, so old ones never match again. */
const MAX_REMEMBERED = 200;

const dismissedSchema = z.array(z.string().min(1));

function restore(): string[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    const result = dismissedSchema.safeParse(raw ? JSON.parse(raw) : []);
    return result.success ? result.data : [];
  } catch {
    return [];
  }
}

// One set for every stack, so dismissing a card hides it everywhere at once.
const [dismissed, setDismissed] = createSignal<ReadonlySet<string>>(
  new Set(typeof localStorage === 'undefined' ? [] : restore())
);

/** Whether the user dismissed this update on this device. */
export function isUpdateDismissed(id: string): boolean {
  return dismissed().has(id);
}

/** Hide an update across stacks and reloads. */
export function dismissUpdate(id: string): void {
  const next = [...dismissed(), id].slice(-MAX_REMEMBERED);
  setDismissed(new Set(next));
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Unavailable storage only loses the dismissal across reloads.
  }
}
