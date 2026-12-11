import type { IUser } from '@core/user';
import type { TaskStatusCategories } from '@property/utils/task-status';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { Accessor } from 'solid-js';
import type { CombinedEntity } from './entityUtils';

export type SelectableOption = {
  id: string;
  label: string;
  disabled?: boolean;
  disabledReason?: string;
};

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
 * An Assignees picker's Agents section: the listed agents leave the people
 * list for a section of their own after it, headed by a note on what
 * assigning one does.
 */
export type AgentSectionConfig = {
  /** What an agent's row says beside its name. */
  hint: (id: string) => string | undefined;
  /** A row that sets up a new agent, for someone with none of their own. */
  create?: Accessor<{ label: string; open: () => void } | undefined>;
  /** Highlight the first agent when the picker opens. */
  startAtAgents?: boolean;
  /** List the agents alone: no People section, and a search finds agents. */
  only?: boolean;
};

export type EntitySelectorConfig = {
  isMultiSelect: boolean;
  placeholder: string;
  /** Replaces "No {entity type} found". */
  emptyMessage?: string;
  specificEntityType?: EntityType | EntityType[] | null;
  selfFilter?: { entityType: EntityType; blockId?: string };
  /** Blocking can select only dependents with cached Edit or Owner permission. */
  requireTaskEdit?: boolean;
  /** Hide new finished task choices for dependency properties only. */
  filterClosedTasks?: boolean;
  /** Authorized status catalog snapshot, when available. */
  statusCategories?: Accessor<TaskStatusCategories>;
  /** Entities already linked to the destination are not selectable again. */
  excludedIds?: Accessor<ReadonlySet<string>>;
  /** Rows not offered, judged by what the row itself says. */
  excludeEntity?: (entity: CombinedEntity) => boolean;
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
  /** Hide automated mailboxes from suggestions unless their full address is typed. */
  hideAutomatedAddresses?: boolean;
  /** A complete typed address names that exact person, also outside
   * `users`: one with a Macro account is offered to pick, and one without is
   * offered to `invite` when given (Share's invite) and never picked. */
  addressLookup?: { invite?: (email: string) => void };
  /** Show every row's checkbox, not only the checked one's: the app's menu
   * checkbox, as in filter menus. */
  visibleCheckboxes?: boolean;
  /** Let the list fill a sized container, such as a sheet, instead of
   * capping it at the popover height. */
  fillHeight?: boolean;
  /** What the search starts with, such as a key typed on the cell that
   * opened the picker. */
  initialSearch?: string;
  /** Offers to create an entity at the end of the list. */
  creation?: EntityCreation;
  /** Lists agents in their own section; see `AgentSectionConfig`. */
  agents?: AgentSectionConfig;
};
