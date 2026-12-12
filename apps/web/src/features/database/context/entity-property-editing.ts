import { type Accessor, createContext, useContext } from 'solid-js';
import type { DatabaseSchemaChange } from '../core/column-schema';
import type { DatabaseViewColumn } from '../core/database-view';
import type {
  EntityPropertyDefinitionChoice,
  SupportedEntityPropertySourceType,
} from '../core/entity-property';

/** An entity-property column to add next to `beside`, or in its place. */
export type NewEntityPropertyColumn = {
  name: string;
  sourceColumnId: string;
  targetPropertyId: string;
  beside: string;
  /** Take `beside`'s place: only for an untyped column that never held a value. */
  replace: boolean;
};

/** Retargeting an existing entity-property column to a new source column or property. */
export type EntityPropertyLinkChange = {
  sourceColumnId: string;
  targetPropertyId: string;
};

/** Reactive property definitions loaded for one entity type. */
export type EntityPropertyDefinitionsRead = {
  definitions: Accessor<readonly EntityPropertyDefinitionChoice[]>;
  loading: Accessor<boolean>;
};

/** Entity-property column editing capabilities for the open table. */
export type EntityPropertyEditing = {
  /** Whether creating new entity-property columns is currently enabled (feature flag). */
  canCreate: Accessor<boolean>;
  /** Every column of the table, in table order, hidden ones too. */
  columns: Accessor<readonly DatabaseViewColumn[]>;
  /** Loads property definitions applicable to `entityType` while `enabled()` holds. */
  useDefinitions: (
    entityType: Accessor<SupportedEntityPropertySourceType | undefined>,
    enabled: Accessor<boolean>
  ) => EntityPropertyDefinitionsRead;
  createEntityPropertyColumn: (
    column: NewEntityPropertyColumn
  ) => DatabaseSchemaChange<string>;
  setEntityProperty: (
    columnId: string,
    change: EntityPropertyLinkChange
  ) => DatabaseSchemaChange;
};

/** Host-supplied feature flag and property catalog reader for entity-property columns. */
export type EntityPropertyHost = Pick<
  EntityPropertyEditing,
  'canCreate' | 'useDefinitions'
>;

export const EntityPropertyEditingContext =
  createContext<Accessor<EntityPropertyEditing | undefined>>();

const NO_ENTITY_PROPERTY_EDITING: Accessor<
  EntityPropertyEditing | undefined
> = () => undefined;

/** Reactive entity-property editing where the grid offers it; viewers and tests read `undefined`. */
export function useEntityPropertyEditing(): Accessor<
  EntityPropertyEditing | undefined
> {
  return useContext(EntityPropertyEditingContext) ?? NO_ENTITY_PROPERTY_EDITING;
}
