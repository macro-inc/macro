import { createUserScopedStorage } from '@core/util/userScopedStorage';
import type { CreatePropertyScope } from '@service-properties/generated/schemas/createPropertyScope';
import { type Accessor, untrack } from 'solid-js';
import { z } from 'zod';

const RECENT_PROPERTY_LIMIT = 20;
const RECENT_PROPERTIES_KEY = 'macro:properties:add-recent:v1';
const STORED = z.object({
  ids: z.array(z.string()).catch([]),
  owner: z.enum(['team', 'user']).optional().catch(undefined),
});
type Stored = z.infer<typeof STORED>;

const EMPTY: Stored = { ids: [] };

/** Puts `id` first, keeping each ID once and at most `limit` of them. */
export function withRecent(
  ids: readonly string[],
  id: string,
  limit = RECENT_PROPERTY_LIMIT
): string[] {
  return [id, ...ids.filter((current) => current !== id)].slice(0, limit);
}

/**
 * Most recently used first, then the rest in their given order. A stable
 * sort, so properties never used keep the catalog's order.
 */
export function sortByRecent<T extends { id: string }>(
  items: readonly T[],
  recentIds: readonly string[]
): T[] {
  const rank = new Map(recentIds.map((id, index) => [id, index]));
  const rankOf = (item: T) => rank.get(item.id) ?? recentIds.length;
  return [...items].sort((left, right) => rankOf(left) - rankOf(right));
}

/**
 * What Add property remembers for the signed-in user on this device: the
 * properties they added most recently and the owner they last created one for.
 * Each read goes to storage, so another open popover's writes are seen.
 */
export function createRecentProperties(userId: Accessor<string | undefined>) {
  const storage = createUserScopedStorage(RECENT_PROPERTIES_KEY);
  const read = (): Stored => {
    const user = untrack(userId);
    if (!user) return EMPTY;
    const raw = storage.read(user);
    if (!raw) return EMPTY;
    try {
      const parsed = STORED.safeParse(JSON.parse(raw));
      return parsed.success ? parsed.data : EMPTY;
    } catch {
      return EMPTY;
    }
  };
  const write = (next: Stored) => {
    const user = untrack(userId);
    if (user) storage.write(user, JSON.stringify(next));
  };

  return {
    ids: () => read().ids,
    owner: (): CreatePropertyScope | undefined => read().owner,
    rememberProperty: (id: string) => {
      const current = read();
      write({ ...current, ids: withRecent(current.ids, id) });
    },
    rememberOwner: (owner: CreatePropertyScope) => {
      write({ ...read(), owner });
    },
  };
}
