import type { IUser } from '@core/user';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { Accessor } from 'solid-js';

export type SelectableOption = { id: string; label: string };

export type OptionSelectorConfig = {
  isMultiSelect: boolean;
  placeholder: string;
  inputType?: 'text' | 'number';
  canAddOption?: (query: string) => boolean;
};

/** One picker over several entity types, in its own wording. */
export type EntityPickerOptions = {
  entityTypes: EntityType[];
  placeholder: string;
  emptyMessage: string;
};

/** An entity a picker created, selected as a listed one would be. */
export type CreatedEntity = {
  id: string;
  entity_type: EntityType;
  name: string;
};

/** Lets a picker create the kind it lists, from the typed name or a composer. */
export type EntityCreation = {
  /** The row offered for a typed name no listed entity has. */
  namedLabel: (name: string) => string;
  /** The row offered while nothing is typed. */
  label: () => string;
  /** Creates one named `name`; undefined when it failed and said why. */
  createNamed: (name: string) => Promise<CreatedEntity | undefined>;
  /** Opens the full composer; the picker closes first. */
  openComposer: () => void;
};

/**
 * The People-and-Agents menu: people rows toggle the selection, and agent
 * rows fill the item's one Agent field instead, replacing its agent.
 */
export type AgentSlot = {
  /** The agent picked so far, if any. */
  selected: Accessor<{ id: string; name: string } | undefined>;
  /** Picks an agent, or clears the field when it is the picked one. */
  toggle: (agent: { id: string; name: string }) => void;
  /**
   * Whether the person has an agent of their own or their team's; without
   * one the Agents section offers `createAgent` after the built-in agents.
   */
  hasOwnAgents: Accessor<boolean>;
  /** Opens the existing agent setup, from the Agents section. */
  createAgent?: () => void;
  /** Open with the Agents section in view and its first agent highlighted. */
  startAtAgents?: boolean;
};

export type EntitySelectorConfig = {
  isMultiSelect: boolean;
  placeholder: string;
  /** Replaces "No {entity type} found". */
  emptyMessage?: string;
  specificEntityType?: EntityType | EntityType[] | null;
  selfFilter?: { entityType: EntityType; blockId?: string };
  /** Entities already linked to the destination are not selectable again. */
  excludedIds?: Accessor<ReadonlySet<string>>;
  /**
   * The listed people outside the viewer's team, whom the list heads as a
   * section between the team and the agents while nothing is typed.
   */
  outsideTeam?: (id: string) => boolean;
  /** Explicit pool for USER pickers (e.g. company owner → team members);
   * replaces the default quick-access people list. */
  users?: Accessor<IUser[]>;
  /** Additional principals offered alongside the default people pool. */
  additionalUsers?: Accessor<IUser[]>;
  /** When the query is a valid email that is not already in the pool,
   * offer it as an "Add {email}" row (calendar guests, share sheets). */
  allowCustomEmail?: boolean;
  /** A complete typed address names that exact person, also outside
   * `users`: one with a Macro account is offered to pick, and one without is
   * offered to `invite` when given (Share's invite) and never picked. */
  addressLookup?: { invite?: (email: string) => void };
  /** Show every row's checkbox, not only the checked one's. */
  visibleCheckboxes?: boolean;
  /** Let the list fill a sized container, such as a sheet, instead of
   * capping it at the popover height. */
  fillHeight?: boolean;
  /** What the search starts with, such as a key typed on the cell that
   * opened the picker. */
  initialSearch?: string;
  /** Offers to create an entity at the end of the list. */
  creation?: EntityCreation;
  /** Lists agents as the item's Agent; see `AgentSlot`. */
  agentSlot?: AgentSlot;
};
