import type {
  BulkUpdateEntityPropertyOptionsResponse,
  EntityPropertyWithDefinition,
  PropertyTargetEntityType as PropertyEntityType,
  PropertyTargetReference,
  SetPropertyValue,
} from '../../generated/properties/types.gen';
import type { FavoriteEntityRef } from '../../generated/storage/types.gen';
import { Lazy, unwrap } from '../utils';
import type { MacroClient } from '../utils/client';
import type { PropertyDefinition } from './properties/property-definition';
import type { PropertyOption } from './properties/property-option';

/** How the entity-addressed APIs (favorites) identify an entity's type. */
export type MacroEntityType = FavoriteEntityRef['entityType'];

/** An entity that can be added to and removed from the user's favorites. */
export interface Favoritable {
  favorite(): Promise<this>;
  unfavorite(): Promise<this>;
}

/**
 * An entity that carries user-defined properties: every {@link PropertiedEntity},
 * and initiatives, which carry them without being favoritable.
 */
export interface Propertied {
  propertyReference(): PropertyTargetReference;
  properties(opts?: {
    includeMetadata?: boolean;
  }): Promise<EntityPropertyWithDefinition[]>;
  setProperty(
    property: PropertyDefinition,
    value?: SetPropertyValue,
  ): Promise<void>;
  updatePropertyOptions(
    changes: PropertyOptionDelta[],
  ): Promise<BulkUpdateEntityPropertyOptionsResponse>;
  deleteProperty(assignment: EntityPropertyWithDefinition): Promise<void>;
}

/** A delta to apply to one multi-select property. */
export interface PropertyOptionDelta {
  /** The multi-select property definition to update. */
  property: PropertyDefinition;
  /** Options to add to the property's current selection. */
  add?: PropertyOption[];
  /** Options to remove from the property's current selection. */
  remove?: PropertyOption[];
}

/** `null` folded into `undefined`, so optional API fields read naturally. */
type Normalized<V> = null extends V
  ? NonNullable<V> | undefined
  : undefined extends V
    ? NonNullable<V> | undefined
    : V;

/** Each handle's lazy detail, for {@link forgetCachedDetail}. */
const CACHED_DETAILS = new WeakMap<object, Lazy<unknown>>();

/**
 * Drop the cached detail of handles a write outside them changed (a merge the
 * namespace commits), as {@link MacroEntity.mutate} does for a handle's own
 * writes, so their next reads refetch.
 */
export function forgetCachedDetail(
  entities: readonly MacroEntity<unknown>[],
): void {
  for (const entity of entities) CACHED_DETAILS.get(entity)?.clear();
}

/**
 * Base for entity handles: a free-to-construct `(client, id)` pair whose
 * detail record loads lazily on first field access and is dropped after any
 * mutation. Subclasses implement {@link fetch} and build their surface from
 * {@link field} and {@link mutate}.
 */
export abstract class MacroEntity<Detail> {
  protected readonly detail: Lazy<Detail>;

  protected constructor(
    protected readonly client: MacroClient,
    public readonly id: string,
    seed?: Detail,
  ) {
    this.detail = new Lazy(() => this.fetch(), seed);
    CACHED_DETAILS.set(this, this.detail);
  }

  /**
   * Seed fields a listing returned, so {@link field} and {@link mappedField}
   * read them without loading the detail. Map listing fields onto detail keys
   * only where both mean the same thing; leave out anything the listing
   * leaves empty or reports differently. Returns this handle.
   */
  protected withListed(fields: Partial<Detail>): this {
    this.detail.know(fields);
    return this;
  }

  /** Load the detail record backing {@link field} accessors. */
  protected abstract fetch(): Promise<Detail>;

  /** A lazy accessor for one detail field, `null` normalized to `undefined`. */
  protected field<K extends keyof Detail>(
    key: K,
  ): () => Promise<Normalized<Detail[K]>> {
    return async () =>
      (await this.readDetailField(key)) as Normalized<Detail[K]>;
  }

  /**
   * Like {@link field}, but maps the raw value through `map` before returning.
   * Used to expose an id field as a handle to the entity it references, e.g.
   * `this.mappedField('owner', (id) => User.byId(this.client, id))`.
   */
  protected mappedField<K extends keyof Detail, T>(
    key: K,
    map: (value: Normalized<Detail[K]>) => T,
  ): () => Promise<T> {
    return async () =>
      map((await this.readDetailField(key)) as Normalized<Detail[K]>);
  }

  private async readDetailField<K extends keyof Detail>(
    key: K,
  ): Promise<Detail[K] | undefined> {
    return (
      this.detail.listedField(key) ??
      (await this.detail.get())[key] ??
      undefined
    );
  }

  toJSON(): { id: string; detail?: Detail } {
    const detail = this.detail.peek();
    return detail === undefined ? { id: this.id } : { id: this.id, detail };
  }

  /** Run a write, unwrap it, and drop the cached detail so reads refetch. */
  protected async mutate<TData>(
    fn: (client: MacroClient) => Promise<{
      data?: TData;
      error?: unknown;
      response?: Response;
    }>,
  ): Promise<TData> {
    const out = unwrap(await fn(this.client));
    this.detail.clear();
    return out;
  }
}

/** An entity the favorites API can address, and so can be (un)favorited. */
export abstract class FavoritableEntity<Detail>
  extends MacroEntity<Detail>
  implements Favoritable
{
  /** How the entity-addressed APIs (favorites) identify this entity's type. */
  abstract readonly entityType: MacroEntityType;

  /**
   * Read the caller's effective permission on this entity.
   *
   * @readonly
   */
  async permission() {
    return unwrap(
      await this.client.storage.getEntityPermission({
        path: { entity_type: this.entityType, entity_id: this.id },
      }),
    );
  }

  /**
   * Add this entity to the user's favorites. Returns this handle for chaining.
   * Plain unwrap: favoriting alters the user's favorites collection, not this
   * entity's own detail, so there's nothing cached to invalidate.
   *
   * @write
   * @idempotent
   */
  async favorite(): Promise<this> {
    unwrap(
      await this.client.storage.addFavorite({
        body: { entityId: this.id, entityType: this.entityType },
      }),
    );
    return this;
  }

  /**
   * Mute notifications about this item for the user only, as Mute in the app
   * does; with `until`, a snooze that ends then. Nobody else's notifications
   * change. Returns this handle for chaining.
   *
   * @write
   */
  async muteNotifications(opts?: {
    /** When notifications resume; must be in the future. Omit to mute until unmuted. */
    until?: Date;
  }): Promise<this> {
    unwrap(
      await this.client.notification.unsubscribeItem({
        path: { item_type: this.entityType, item_id: this.id },
        ...(opts?.until
          ? { query: { snoozed_until: opts.until.toISOString() } }
          : {}),
      }),
    );
    return this;
  }

  /** Resume notifications about this item, ending a mute or snooze. Returns this handle for chaining.
   *
   * @write
   */
  async unmuteNotifications(): Promise<this> {
    unwrap(
      await this.client.notification.removeUnsubscribeItem({
        path: { item_type: this.entityType, item_id: this.id },
      }),
    );
    return this;
  }

  /**
   * Remove this entity from the user's favorites. Returns this handle for chaining.
   *
   * @write
   * @idempotent
   */
  async unfavorite(): Promise<this> {
    unwrap(
      await this.client.storage.removeFavoriteByEntity({
        path: {
          entity_type: this.entityType,
          entity_id: this.id,
        },
      }),
    );
    return this;
  }
}

/** A favoritable entity that also carries user-defined properties. */
export abstract class PropertiedEntity<Detail>
  extends FavoritableEntity<Detail>
  implements Propertied
{
  /**
   * This entity's type in the properties service, which names types
   * differently from {@link entityType} (e.g. `THREAD` for `email_thread`).
   */
  protected abstract readonly propertyEntityType: PropertyEntityType;

  /**
   * This entity's reference for bulk property operations.
   *
   * @readonly
   */
  propertyReference(): PropertyTargetReference {
    return { entity_type: this.propertyEntityType, entity_id: this.id };
  }

  /**
   * The properties set on this entity, each with its definition, value, and options.
   *
   * @readonly
   */
  properties(opts?: {
    includeMetadata?: boolean;
  }): Promise<EntityPropertyWithDefinition[]> {
    return readEntityProperties(this.client, this.propertyReference(), opts);
  }

  /**
   * Set a property value on this entity, or attach the property without a
   * value when `value` is omitted. The value is tagged by `type`: a select
   * takes an option's id (from `definition.options()`), a people or item
   * property takes references with their entity type in capitals (`USER`,
   * `TASK`, `INITIATIVE`, ...), and a multi-value property replaces the whole
   * list, so read {@link properties} first to add to it.
   *
   * @example Set a status, assign people, and make a task a subtask.
   * ```ts
   * await initiative.setProperty(status, { type: 'select_option', option_id: inProgress.id });
   * await initiative.setProperty(assignees, {
   *   type: 'multi_entity_reference',
   *   references: [{ entity_type: 'USER', entity_id: user.id }],
   * });
   * const parentTask = macro.properties.definition('00000001-0000-0000-0000-000000000005');
   * await subtask.setProperty(parentTask, {
   *   type: 'entity_reference',
   *   reference: { entity_type: 'TASK', entity_id: parent.id },
   * });
   * ```
   *
   * @write
   * @idempotent
   */
  setProperty(
    property: PropertyDefinition,
    value?: SetPropertyValue,
  ): Promise<void> {
    return setEntityProperty(
      this.client,
      this.propertyReference(),
      property,
      value,
    );
  }

  /**
   * Apply multi-select option deltas atomically across this entity's properties.
   *
   * @write
   * @idempotent
   * @mcp-exclude Takes a handle built from a listing record, which an MCP call can't reference.
   */
  updatePropertyOptions(
    changes: PropertyOptionDelta[],
  ): Promise<BulkUpdateEntityPropertyOptionsResponse> {
    return updateEntityPropertyOptions(
      this.client,
      this.propertyReference(),
      changes,
    );
  }

  /**
   * Clear one property's value on this item, given its {@link properties}
   * entry; the item itself and the property's definition are kept.
   *
   * @destructive
   * @idempotent
   */
  deleteProperty(assignment: EntityPropertyWithDefinition): Promise<void> {
    return deleteEntityProperty(this.client, assignment);
  }
}

/**
 * The properties set on one entity, each with its definition, value, and
 * options. Shared by every {@link Propertied} handle.
 */
export async function readEntityProperties(
  client: MacroClient,
  target: PropertyTargetReference,
  opts?: { includeMetadata?: boolean },
): Promise<EntityPropertyWithDefinition[]> {
  const { properties } = unwrap(
    await client.properties.getEntityProperties({
      path: target,
      query:
        opts?.includeMetadata !== undefined
          ? { include_metadata: opts.includeMetadata }
          : undefined,
    }),
  );
  return properties;
}

/** Set one property on an entity, or attach it without a value when `value` is omitted. */
export async function setEntityProperty(
  client: MacroClient,
  target: PropertyTargetReference,
  property: PropertyDefinition,
  value?: SetPropertyValue,
): Promise<void> {
  unwrap(
    await client.properties.setEntityProperty({
      path: { ...target, property_id: property.id },
      body: { value: value ?? null },
    }),
  );
}

/** Apply multi-select option deltas atomically across one entity's properties. */
export async function updateEntityPropertyOptions(
  client: MacroClient,
  target: PropertyTargetReference,
  changes: PropertyOptionDelta[],
): Promise<BulkUpdateEntityPropertyOptionsResponse> {
  return unwrap(
    await client.properties.bulkUpdateEntityPropertyOptions({
      path: target,
      body: {
        properties: changes.map((change) => ({
          property_id: change.property.id,
          ...(change.add
            ? { add_option_ids: change.add.map((option) => option.id) }
            : {}),
          ...(change.remove
            ? { remove_option_ids: change.remove.map((option) => option.id) }
            : {}),
        })),
      },
    }),
  );
}

/** Clear one property's value, given the entity's {@link Propertied.properties} entry. */
export async function deleteEntityProperty(
  client: MacroClient,
  assignment: EntityPropertyWithDefinition,
): Promise<void> {
  unwrap(
    await client.properties.deleteEntityProperty({
      path: { entity_property_id: assignment.property.id },
    }),
  );
}
