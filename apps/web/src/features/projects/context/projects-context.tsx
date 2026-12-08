import type { createTaskWithProperties } from '@block-md/util/taskComposerProperties';
import type { Property, PropertyApiValues } from '@property/types';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import type { Accessor, JSX, ParentProps } from 'solid-js';
import { createContext, useContext } from 'solid-js';
import type { ProjectTemplates } from '../../project-templates/context/project-templates';
import type { ProjectTemplateApplication } from '../../project-templates/core/template';
import type { ProjectAssignmentResult } from '../core/assignment';
import type {
  Project,
  ProjectDetail,
  ProjectFilters,
  ProjectIdentity,
} from '../core/project';
import type {
  PipelineRecord,
  ProjectReference,
} from '../core/project-reference';

export type ProjectRow = {
  project: Project;
  properties: readonly Property[];
  /** The project's tag values, as Soup returns them. */
  tagProperties?: SoupProperty[];
};

export type ProjectsSource = {
  rows: Accessor<readonly ProjectRow[] | undefined>;
  loading: Accessor<boolean>;
  error: Accessor<Error | undefined>;
  hasMore: Accessor<boolean>;
  loadingMore: Accessor<boolean>;
  loadMore(): Promise<void>;
  refresh(): Promise<void>;
};

export type ProjectSource = {
  project: Accessor<ProjectDetail | undefined>;
  properties: Accessor<readonly Property[]>;
  loading: Accessor<boolean>;
  error: Accessor<Error | undefined>;
  refresh(): Promise<void>;
};

/** What a label needs: the name and icon, without the counts, members and sharing. */
export type ProjectIdentitySource = {
  project: Accessor<ProjectIdentity | undefined>;
};

export type ProjectPropertyDraft = {
  property: Property;
  value: PropertyApiValues;
};

export type ProjectCreationInput = {
  name: string;
  /** Markdown that seeds the description surface. */
  description: string;
  shareWithTeam: boolean;
  /** Optional Drive folder ID where the new project sits (null/undefined = Drive root). */
  parentFolderId?: string | null;
  properties: readonly ProjectPropertyDraft[];
  /** Tag option ids drafted per tag set definition. */
  tags?: readonly ProjectTagDraft[];
  /** The selected template and durable creation identity; absent for ordinary creation. */
  templateApplication?: ProjectTemplateApplication;
};

export type ProjectTagDraft = {
  propertyDefinitionId: string;
  optionIds: readonly string[];
};

/** Capabilities supplied by the production entry point or by a test. */
/** The rows naming a project, and how one opens where it lives. */
export type ProjectReferencesSource = {
  references: Accessor<ProjectReference[]>;
  /** The list could not be read and holds nothing to show. */
  failed: Accessor<boolean>;
  retry(): void;
  open(reference: ProjectReference, newSplit: boolean): void;
  /**
   * The name and icon of the company or person a deal is for, named through
   * its pipeline when the viewer can't open the record; the name is undefined
   * while that read is pending.
   */
  recordDisplay(
    pipelineId: Accessor<string>,
    record: Accessor<PipelineRecord>
  ): { name: Accessor<string | undefined>; icon: Accessor<JSX.Element> };
};

export type ProjectsContext = {
  /** Optional template capabilities; feature rollout gates their entry points. */
  templates?: ProjectTemplates;
  userId: Accessor<string | undefined>;
  /**
   * Whether a project's dates read as a range and edit their start too; see
   * `enable-task-start-date`. A host without it shows the due date alone.
   */
  startDatesEnabled?: Accessor<boolean>;
  /**
   * Whether project Drive folders, location controls, and Files tab are on;
   * see `enable-project-folders`. A host without it omits them.
   */
  projectFoldersEnabled?: Accessor<boolean>;
  /**
   * Companies and Contacts in a project's Properties panel: empty rows for
   * people who can use CRM, and the definitions the panel leaves out, set or
   * not, for everyone else. A host without CRM supplies none, and its panel
   * shows neither.
   */
  crmRecordRows?: {
    defaults: Accessor<Property[]>;
    hiddenDefinitionIds: Accessor<readonly string[]>;
  };
  createCollectionSource(
    filters?: Accessor<ProjectFilters>,
    enabled?: Accessor<boolean>
  ): ProjectsSource;
  createProjectSource(id: Accessor<string>): ProjectSource;
  createProjectIdentitySource(id: Accessor<string>): ProjectIdentitySource;
  /** The project's Referenced by; a host without it lists none. */
  createReferencesSource?(id: Accessor<string>): ProjectReferencesSource;
  createPropertyDefinitionsSource(): {
    properties: Accessor<readonly Property[]>;
    loading: Accessor<boolean>;
    error: Accessor<Error | undefined>;
  };
  createCommands(): {
    /** One request creates the task with its Project property set. */
    createTask(
      projectId: string,
      ...args: Parameters<typeof createTaskWithProperties>
    ): ReturnType<typeof createTaskWithProperties>;
    pending: Accessor<boolean>;
    /** One request creates the project with its property values. */
    create(input: ProjectCreationInput): Promise<ProjectDetail>;
    rename(id: string, name: string): Promise<void>;
    setMembers(id: string, memberIds: string[]): Promise<void>;
    /** Moves the project to another Drive folder (null = Drive root). */
    moveToFolder?(id: string, parentFolderId: string | null): Promise<void>;
    /** Ensures the project has a backing Drive folder and returns its folder ID. */
    ensureFolder?(id: string): Promise<string>;
    /** Sets or, without a project, clears each task's Project property. */
    assignTasks(
      projectId: string | undefined,
      taskIds: readonly string[]
    ): Promise<ProjectAssignmentResult[]>;
    /** Resolves once the server deletes the project and, for at most a
     * second, the cache drops it; the refresh it starts runs on behind it. */
    delete(id: string): Promise<void>;
    /** Deletes each project and refreshes once; resolves with the ids that failed. */
    deleteMany(ids: readonly string[]): Promise<string[]>;
    saveProperty(
      id: string,
      property: Property,
      value: PropertyApiValues
    ): Promise<void>;
    /** Saves every value as one batch; rejects when any of them fails. */
    saveProperties(
      updates: readonly (ProjectPropertyDraft & { id: string })[]
    ): Promise<void>;
  };
};

const Context = createContext<ProjectsContext>();

export function ProjectsProvider(
  props: ParentProps<{ context: ProjectsContext }>
) {
  return (
    <Context.Provider value={props.context}>{props.children}</Context.Provider>
  );
}

export function useProjectsContext(): ProjectsContext {
  const context = useContext(Context);
  if (!context) throw new Error('ProjectsProvider is required');
  return context;
}
