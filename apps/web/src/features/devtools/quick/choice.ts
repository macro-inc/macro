import { makePersistedState } from '@app/lib/persistence';
import { createSignal } from 'solid-js';
import { z } from 'zod';
import type { OfferedControl } from './registry';

const STORAGE_KEY = 'macro:devtools:quick';

const choiceSchema = z.array(z.string());

/**
 * The ids of the quick controls the user chose, in the order they show.
 * Undefined until the user customizes: the defaults show.
 */
export const [quickChoice, setQuickChoice] = makePersistedState(
  createSignal<string[]>(),
  {
    storages: {
      restore: () => {
        const stored = localStorage.getItem(STORAGE_KEY);
        if (stored === null) return undefined;
        const parsed = choiceSchema.safeParse(JSON.parse(stored));
        return parsed.success ? parsed.data : undefined;
      },
      write: (value) => {
        if (value === undefined) localStorage.removeItem(STORAGE_KEY);
        else localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
      },
    },
  }
);

/**
 * The chosen controls that are offered now, in the chosen order. With no
 * choice, the defaults in the order they are offered.
 */
export function chosenControls(
  offered: OfferedControl[],
  choice: string[] | undefined
): OfferedControl[] {
  if (!choice) return offered.filter((control) => control.default);
  return choice.flatMap(
    (id) => offered.find((control) => control.id === id) ?? []
  );
}

/** The row: the chosen controls, then each `always` control not among them. */
export function shownControls(
  offered: OfferedControl[],
  choice: string[] | undefined
): OfferedControl[] {
  const chosen = chosenControls(offered, choice);
  return [
    ...chosen,
    ...offered.filter((control) => control.always && !chosen.includes(control)),
  ];
}

/** `ids` without `id`, or with it added at the end. */
export function toggled(ids: string[], id: string): string[] {
  return ids.includes(id) ? ids.filter((other) => other !== id) : [...ids, id];
}

/** `ids` with `id` one place earlier (`by` -1) or later. The same at an end. */
export function moved(ids: string[], id: string, by: -1 | 1): string[] {
  const from = ids.indexOf(id);
  const to = from + by;
  if (from < 0 || to < 0 || to >= ids.length) return ids;

  const next = [...ids];
  [next[from], next[to]] = [next[to], next[from]];
  return next;
}
