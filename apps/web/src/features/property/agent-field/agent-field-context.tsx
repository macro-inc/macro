import {
  buildAgentDefaultProperty,
  buildAssigneesDefaultProperty,
} from '@entity/extractors-property/property-helpers';
import {
  type Accessor,
  createContext,
  type ParentProps,
  useContext,
} from 'solid-js';
import { useMaybePropertiesContext } from '../context/PropertiesContext';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property, PropertyApiValues } from '../types';

/** What the confirmation for a project agent names. */
export type AgentFieldProject = {
  name: string;
  /**
   * Reads how many live tasks are in the project now; undefined when unknown.
   * Read only when an agent is about to be added.
   */
  taskCount: () => Promise<number | undefined>;
};

/**
 * The two properties the People-and-Agents menu writes on one task or
 * project: people into Assignees, the one agent into Agent.
 */
export type AgentField = {
  entityType: string;
  assignees: Accessor<Property>;
  agent: Accessor<Property>;
  save: (property: Property, value: PropertyApiValues) => Promise<void>;
  /** Set on a project, for the confirmation adding its agent asks. */
  project?: Accessor<AgentFieldProject | undefined>;
};

const AgentFieldContext = createContext<AgentField>();

/** Supplies the Agent field where no `PropertiesProvider` describes the item. */
export function AgentFieldProvider(props: ParentProps<{ field: AgentField }>) {
  return (
    <AgentFieldContext.Provider value={props.field}>
      {props.children}
    </AgentFieldContext.Provider>
  );
}

function findProperty(properties: readonly Property[], definitionId: string) {
  return properties.find(
    (property) => property.propertyDefinitionId === definitionId
  );
}

/** The item's Agent property, or its placeholder until one is set. */
export function agentPropertyIn(properties: readonly Property[]): Property {
  return (
    findProperty(properties, SYSTEM_PROPERTY_IDS.AGENT) ??
    buildAgentDefaultProperty()
  );
}

/** The item's Assignees property, or its placeholder. */
export function assigneesPropertyIn(properties: readonly Property[]): Property {
  return (
    findProperty(properties, SYSTEM_PROPERTY_IDS.ASSIGNEES) ??
    buildAssigneesDefaultProperty()
  );
}

/**
 * The Agent field of the item being edited: an explicit provider's, or one
 * read from the enclosing task's or project's `PropertiesProvider`. Elsewhere
 * (a list cell, a property with no item around it) there is none, and each
 * property's picker lists only what it holds.
 */
export function useAgentField(): AgentField | undefined {
  const explicit = useContext(AgentFieldContext);
  if (explicit) return explicit;
  const properties = useMaybePropertiesContext();
  if (!properties) return undefined;
  if (
    properties.entityType !== 'TASK' &&
    properties.entityType !== 'INITIATIVE'
  )
    return undefined;
  return {
    entityType: properties.entityType,
    assignees: () => assigneesPropertyIn(properties.properties()),
    agent: () => agentPropertyIn(properties.properties()),
    save: properties.saveHandler.saveProperty,
    project:
      properties.entityType === 'INITIATIVE'
        ? () => ({
            name: properties.documentName ?? '',
            taskCount: async () => undefined,
          })
        : undefined,
  };
}
