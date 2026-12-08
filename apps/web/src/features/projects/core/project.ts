import type { EntityAppearance } from '../../entity-appearance/core/appearance';
/** User-facing project identity. It is an initiative, never a folder. */
export type Project = {
  id: string;
  name: string;
  appearance?: EntityAppearance | null;
  /** Backing folder ID in Drive, if provisioned. */
  folderId?: string | null;
  /** Parent folder ID in Drive where this project is nested (null = Drive root). */
  parentFolderId?: string | null;
  updatedAt: string;
  createdAt?: string;
  access?: ProjectAccess;
  taskCount?: number;
  completedTaskCount?: number;
};

export type ProjectScope = 'all' | 'assigned-to-me' | 'created-by-me';

export type ProjectAccess = 'view' | 'comment' | 'edit' | 'owner';

/** What chips and previews may read; counts and membership stay on the project view. */
export type ProjectIdentity = Pick<Project, 'id' | 'name' | 'appearance'> & {
  ownerId: string;
  access: ProjectAccess;
};

export type ProjectDetail = Project & {
  ownerId: string;
  memberIds: readonly string[];
  taskIds: readonly string[];
  access: ProjectAccess;
  createdAt: string;
};

/**
 * The most tags a Projects filter selects, in entry state and saved views.
 * Soup checks a project's tags against every selected option, so each one
 * adds work per listed project.
 */
export const MAX_PROJECT_TAG_FILTERS = 10;
/**
 * The most tag sets a Projects filter spans: a viewer picks from their own set
 * and their team's. Soup checks each set once per project it lists, and with
 * stale statistics more sets with several options each take seconds, so a
 * restored view can't ask for more.
 */
export const MAX_PROJECT_TAG_SETS = 2;

/** How many tag sets these tag filters span. */
export function projectTagSetCount(
  tags: readonly { propertyDefinitionId: string }[]
) {
  return new Set(tags.map((tag) => tag.propertyDefinitionId)).size;
}

/** A selected tag: an option of the tag definition that owns its set. */
export type ProjectTagFilter = {
  propertyDefinitionId: string;
  optionId: string;
};

export type ProjectFilters = {
  query?: string;
  status?: string;
  priority?: string;
  assignee?: string;
  owner?: string;
  dueBefore?: string;
  dueAfter?: string;
  /** Matches projects with any of these tags. */
  tags?: readonly ProjectTagFilter[];
  sort?: 'updated' | 'created';
  descending?: boolean;
  /** Only projects linked to this CRM company or contact. */
  crmRecord?: { type: 'company' | 'contact'; id: string };
};

export type ProjectListGroupBy =
  | 'none'
  | 'status'
  | 'priority'
  | 'assignee'
  | 'tag';

/** Persisted presentation and editable filters, separate from search and scroll. */
export type ProjectCollectionSettings = {
  layout: 'list' | 'gantt';
  status: string;
  priority: string;
  dueBefore: string;
  dueAfter: string;
  mine: boolean;
  /**
   * Selected tags, bound to their definitions so a tag the viewer can no
   * longer see still filters; a project matches any of them.
   */
  tags: ProjectTagFilter[];
  sort: NonNullable<ProjectFilters['sort']>;
  groupBy: ProjectListGroupBy;
};

export const DEFAULT_PROJECT_SETTINGS: ProjectCollectionSettings = {
  layout: 'list',
  status: '',
  priority: '',
  dueBefore: '',
  dueAfter: '',
  mine: false,
  tags: [],
  sort: 'updated',
  groupBy: 'status',
};

export type TaskProjectReference =
  | { state: 'none' }
  | { state: 'unavailable' }
  | {
      state: 'visible';
      id: string;
      name: string;
      appearance?: EntityAppearance | null;
    };

export const canEditProject = (project: Pick<Project, 'access'>) =>
  project.access === 'edit' || project.access === 'owner';

export const canDeleteProject = (project: Pick<Project, 'access'>) =>
  project.access === 'owner';

export const canDiscussProject = (project: ProjectDetail) =>
  project.access !== 'view';

export type ProjectSection = 'overview' | 'tasks' | 'files' | 'time';

export function isProjectSection(value: unknown): value is ProjectSection {
  return (
    value === 'overview' ||
    value === 'tasks' ||
    value === 'files' ||
    value === 'time'
  );
}

/** A project's sections: Files when project folders are on, Time when time tracking is on. */
export function projectSections(
  timeTracking: boolean,
  projectFolders = false
): readonly ProjectSection[] {
  const sections: ProjectSection[] = ['overview', 'tasks'];
  if (projectFolders) sections.push('files');
  if (timeTracking) sections.push('time');
  return sections;
}

/**
 * The section a project route shows: a gated section opened with its flag known
 * off shows the Overview. A flag still loading is not off.
 */
export function shownProjectSection(
  section: ProjectSection,
  timeTracking: { enabled: boolean; loading: boolean },
  projectFolders: { enabled: boolean; loading: boolean } = {
    enabled: false,
    loading: false,
  }
): ProjectSection {
  if (section === 'time' && !timeTracking.enabled && !timeTracking.loading)
    return 'overview';
  if (section === 'files' && !projectFolders.enabled && !projectFolders.loading)
    return 'overview';
  return section;
}
