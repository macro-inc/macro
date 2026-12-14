import {
  FRECENCY_TABLE_SCHEMA,
  type FrecencyTable,
  frecencyScore,
  recordVisit,
} from '@core/util/frecency';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { createSignal } from 'solid-js';

/**
 * Each person's item opens on this device, ranked by frecency
 * (`@core/util/frecency`), for Cmd+K. Kept in localStorage per user, so a cold
 * load ranks by it before anything else has loaded.
 */
const STORAGE = createUserScopedStorage('macro:visit-frecency:v1');

const tables = new Map<string, FrecencyTable>();
// Bumped on every recorded open so rankings that read scores re-run.
const [version, setVersion] = createSignal(0);

function parseTable(raw: string | null): FrecencyTable {
  if (!raw) return {};
  let json: unknown;
  try {
    json = JSON.parse(raw);
  } catch {
    return {};
  }
  const parsed = FRECENCY_TABLE_SCHEMA.safeParse(json);
  return parsed.success ? parsed.data : {};
}

function tableFor(userId: string): FrecencyTable {
  const known = tables.get(userId);
  if (known) return known;
  const table = parseTable(STORAGE.read(userId));
  tables.set(userId, table);
  return table;
}

/** Records that `userId` opened `itemId` now. Opens close together count once. */
export function recordItemVisit(userId: string, itemId: string): void {
  const table = tableFor(userId);
  const next = recordVisit(table, itemId, Date.now());
  if (next === table) return;
  tables.set(userId, next);
  STORAGE.write(userId, JSON.stringify(next));
  setVersion((value) => value + 1);
}

/**
 * A scorer for one ranking pass: an item's frecency now, counting an item
 * with no recorded opens as opened once at `lastViewedMs`. Reactive: reading
 * it in a memo re-runs the memo when an open is recorded.
 */
export function visitFrecencyScorer(
  userId: string | undefined
): (itemId: string, lastViewedMs?: number) => number {
  version();
  const table = userId ? tableFor(userId) : {};
  const nowMs = Date.now();
  return (itemId, lastViewedMs) =>
    frecencyScore(table[itemId], lastViewedMs, nowMs);
}

/** Test seam: forget loaded tables so the next read comes from storage. */
export function resetVisitFrecencyForTests(): void {
  tables.clear();
}
