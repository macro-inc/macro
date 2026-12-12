/**
 * The settings view of one policy: per kind (read, write, send, delete) a
 * default and the entities or methods excepted from it, and the entry changes
 * each choice in settings makes. Pure: the catalog and entries come in, the
 * table and `PUT /policies/{policyId}/entries` bodies come out.
 */

import {
  PERMISSION_KINDS,
  type PermissionKind,
  type PermissionState,
  type PermissionTarget,
} from './model';
import { DEFAULT_STATE, sameTarget } from './permissions';

/** One SDK method a policy can name (`GET /agent-permissions/catalog`). */
export type CatalogMethod = {
  method: string;
  kind: PermissionKind;
  summary: string;
};

/** An SDK entity, its label for people, and its methods. */
export type CatalogEntity = {
  entity: string;
  label: string;
  methods: CatalogMethod[];
};

/** The vocabulary policies are written in. */
export type PermissionCatalog = {
  kinds: PermissionKind[];
  entities: CatalogEntity[];
};

/** A stored entry, without its audit fields: all the table needs. */
export type TableEntry = { target: PermissionTarget; state: PermissionState };

/** The body of `PUT /agent-permissions/policies/{policyId}/entries`. */
export type EntriesUpdate = {
  set: TableEntry[];
  clear: PermissionTarget[];
};

/** An entity excepted from its kind's default, or one method. */
export type KindException =
  | { type: 'entity'; entity: string; label: string; state: PermissionState }
  | {
      type: 'method';
      method: string;
      entity: string;
      label: string;
      summary: string;
      state: PermissionState;
    };

/** An entity an exception can be added for. */
export type EntityOption = { entity: string; label: string };

/** One action row of the table. */
export type KindRow = {
  kind: PermissionKind;
  /** The kind's default: its entry, else the constant fallback. */
  defaultState: PermissionState;
  exceptions: KindException[];
  /** Entities with methods of this kind and no exception of their own. */
  options: EntityOption[];
  /** How many of those follow the default. */
  followingDefault: number;
};

/** A choice in an exception's menu: a state, or back to the default. */
export type ExceptionChoice = PermissionState | 'default';

function entryState(
  entries: readonly TableEntry[],
  target: PermissionTarget
): PermissionState | undefined {
  return entries.find((entry) => sameTarget(entry.target, target))?.state;
}

function hasKind(entity: CatalogEntity, kind: PermissionKind): boolean {
  return entity.methods.some((method) => method.kind === kind);
}

/** Where each catalog method lives, for method entries. */
function methodIndex(catalog: PermissionCatalog) {
  const index = new Map<
    string,
    { entity: CatalogEntity; method: CatalogMethod }
  >();
  for (const entity of catalog.entities) {
    for (const method of entity.methods) {
      index.set(method.method, { entity, method });
    }
  }
  return index;
}

/** Catalog kinds in their fixed order; the four when the catalog has none. */
function tableKinds(catalog: PermissionCatalog): PermissionKind[] {
  const known = new Set(catalog.kinds);
  const kinds = PERMISSION_KINDS.filter((kind) => known.has(kind));
  return kinds.length > 0 ? kinds : [...PERMISSION_KINDS];
}

/**
 * The table for `entries` over `catalog`: one row per kind with its default,
 * its entity exceptions (catalog order) then method exceptions (key order).
 * An entry naming an entity or method the catalog no longer lists is left
 * out: the server keeps it, but no SDK method can match it.
 */
export function permissionTable(
  catalog: PermissionCatalog,
  entries: readonly TableEntry[]
): KindRow[] {
  const methods = methodIndex(catalog);
  return tableKinds(catalog).map((kind) => {
    const defaultState = entryState(entries, { kind }) ?? DEFAULT_STATE;
    const candidates = catalog.entities.filter((entity) =>
      hasKind(entity, kind)
    );
    const entityExceptions: KindException[] = [];
    const options: EntityOption[] = [];
    for (const entity of candidates) {
      const state = entryState(entries, { entity: entity.entity, kind });
      if (state === undefined) {
        options.push({ entity: entity.entity, label: entity.label });
      } else {
        entityExceptions.push({
          type: 'entity',
          entity: entity.entity,
          label: entity.label,
          state,
        });
      }
    }
    const methodExceptions = entries
      .flatMap((entry): KindException[] => {
        if (!('method' in entry.target)) return [];
        const found = methods.get(entry.target.method);
        if (!found || found.method.kind !== kind) return [];
        return [
          {
            type: 'method',
            method: found.method.method,
            entity: found.entity.entity,
            label: found.entity.label,
            summary: found.method.summary,
            state: entry.state,
          },
        ];
      })
      .sort((a, b) =>
        a.type === 'method' && b.type === 'method'
          ? a.method.localeCompare(b.method)
          : 0
      );
    return {
      kind,
      defaultState,
      exceptions: [...entityExceptions, ...methodExceptions],
      options,
      followingDefault: options.length,
    };
  });
}

/**
 * What picking `state` on an exception's toggle means under a `defaultState`
 * default: the same state as the default drops the exception, so the entity
 * follows the default again.
 */
export function exceptionChoice(
  state: PermissionState,
  defaultState: PermissionState
): ExceptionChoice {
  return state === defaultState ? 'default' : state;
}

/** Entities matching `search` by label or name, in their order. */
export function filterEntityOptions(
  options: readonly EntityOption[],
  search: string
): EntityOption[] {
  const needle = search.trim().toLowerCase();
  if (!needle) return [...options];
  return options.filter(
    (option) =>
      option.label.toLowerCase().includes(needle) ||
      option.entity.toLowerCase().includes(needle)
  );
}

/** Set a kind's default. */
export function setDefaultUpdate(
  kind: PermissionKind,
  state: PermissionState
): EntriesUpdate {
  return { set: [{ target: { kind }, state }], clear: [] };
}

/** Set an exception's state, or clear it ("Use default"). */
export function exceptionUpdate(
  target: PermissionTarget,
  choice: ExceptionChoice
): EntriesUpdate {
  if (choice === 'default') return { set: [], clear: [target] };
  return { set: [{ target, state: choice }], clear: [] };
}

/** The target an exception row stands for. */
export function exceptionTarget(
  kind: PermissionKind,
  exception: KindException
): PermissionTarget {
  return exception.type === 'method'
    ? { method: exception.method }
    : { entity: exception.entity, kind };
}

/**
 * `entries` after `update`, as the server would store them: clears first,
 * then sets replace an entry with the same target or add one. Used for the
 * new-agent draft and for showing a change before the server answers.
 */
export function applyUpdate<E extends TableEntry>(
  entries: readonly E[],
  update: EntriesUpdate,
  build: (entry: TableEntry) => E
): E[] {
  const kept = entries.filter(
    (entry) =>
      !update.clear.some((target) => sameTarget(target, entry.target)) &&
      !update.set.some((set) => sameTarget(set.target, entry.target))
  );
  return [...kept, ...update.set.map(build)];
}

/** The plain entries of a policy, to start a draft of an agent's own. */
export function draftEntries(entries: readonly TableEntry[]): TableEntry[] {
  return entries.map(({ target, state }) => ({ target, state }));
}

/**
 * Takes back one update that failed: each target it named gets its entry
 * from `before` again (or none), and every other entry stays as it is now,
 * so an edit that saved meanwhile keeps showing.
 */
export function undoUpdate<E extends TableEntry>(
  entries: readonly E[],
  before: readonly E[],
  update: EntriesUpdate
): E[] {
  const targets = [...update.set.map((set) => set.target), ...update.clear];
  const named = (entry: E) =>
    targets.some((target) => sameTarget(target, entry.target));
  return [...entries.filter((entry) => !named(entry)), ...before.filter(named)];
}
