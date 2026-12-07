import { ReactiveMap } from '@solid-primitives/map';
import { batch, untrack } from 'solid-js';

type Floor = { stamp: string; expiresAt?: number };

// What a long session keeps; the oldest raise goes first.
const MAX_FLOORS = 200;

/**
 * Optimistic timestamp floors keyed by entity id.
 *
 * A stamp the client already knows about (its own mutation, a notification
 * that just arrived) can be overtaken by a refetch that started before the
 * server recorded it and so returns the OLD value; the normalized cache's
 * field-merge would let that stale page overwrite the fresher stamp. Instead
 * of racing the server, stamps are recorded here and reads resolve to
 * max(server, floor). By default an entry clears when the value catches up.
 * Consumers that also map optimistic snapshots can retain floors briefly:
 * seeing the local stamp is not proof that an older refetch cannot arrive.
 * Either way at most 200 floors are kept, the oldest raise dropped first.
 *
 * Reads are reactive per entity: a GraphQL list maps each row in its own
 * computation and keeps the same record when only the floor moves, so
 * raising an entity's floor maps again the rows that read that entity, and
 * no other row.
 *
 * Free of app imports on purpose: floors sit below the normalized cache, the
 * entity mappers, and the list-view gates, which would otherwise form an
 * import cycle.
 */
export function createStampFloors(options: { retainForMs?: number } = {}) {
  const floors = new ReactiveMap<string, Floor>();
  const { retainForMs } = options;

  // A read must not write the map, or the computation reading it would run
  // again at once. Clear the floor after the read, unless a raise has
  // replaced it since.
  function clearAfterRead(entityId: string, floor: Floor): void {
    queueMicrotask(() => {
      if (untrack(() => floors.get(entityId)) === floor)
        floors.delete(entityId);
    });
  }

  // Tracks only `entityId` when read in a computation.
  function readFloor(entityId: string) {
    const floor = floors.get(entityId);
    if (floor?.expiresAt !== undefined && floor.expiresAt <= Date.now()) {
      clearAfterRead(entityId, floor);
      return undefined;
    }
    return floor;
  }

  return {
    /** Record `stamp` as the entity's floor unless a newer one is held. */
    raise(entityId: string, stamp: string): void {
      // A raise must not track, or raising a floor inside a computation would
      // make it depend on its own write.
      untrack(() => {
        const current = readFloor(entityId);
        if (
          current !== undefined &&
          new Date(stamp).getTime() <= new Date(current.stamp).getTime()
        )
          return;
        batch(() => {
          // Re-insert, so the map's order is raise order for the cap below.
          floors.delete(entityId);
          floors.set(entityId, {
            stamp,
            expiresAt:
              retainForMs === undefined ? undefined : Date.now() + retainForMs,
          });
          // Cap the session state: retained floors do not clear on reads, and
          // a floor no list reads (an own touch on an entity no list shows)
          // never meets the read that would clear it.
          if (floors.size > MAX_FLOORS) {
            const oldest = floors.keys().next().value;
            if (oldest !== undefined) floors.delete(oldest);
          }
        });
      });
    },

    /**
     * The snapshot value unless a newer floor exists. Retained floors expire
     * by age, not by reading an optimistic snapshot equal to the floor.
     */
    resolve(
      entityId: string,
      serverValue: string | null | undefined
    ): string | null | undefined {
      const floor = readFloor(entityId);
      if (floor === undefined) return serverValue;
      if (
        serverValue &&
        new Date(serverValue).getTime() >= new Date(floor.stamp).getTime()
      ) {
        if (retainForMs === undefined) clearAfterRead(entityId, floor);
        return serverValue;
      }
      return floor.stamp;
    },

    has(entityId: string): boolean {
      return readFloor(entityId) !== undefined;
    },

    /** Test-only: reset all floors between cases. */
    clear(): void {
      floors.clear();
    },
  };
}
