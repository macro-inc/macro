import type { ApplyRequest } from '@service-storage/generated/schemas/applyRequest';
import {
  fillTemplate,
  type TemplateContents,
} from '../../templates/core/contents';

export const MAX_STARTER_TASKS = 100;

/** Editor-only blueprint state. Transport conversion belongs to the query adapter. */
export type StarterTaskDraft = {
  key: string;
  contents: TemplateContents;
  taskTemplate?: { id: string; name: string };
  assignee:
    | { kind: 'unassigned' }
    | { kind: 'lead' }
    | { kind: 'person'; userId: string };
  /** The agent (a `bot|` id) the task starts with, as its own Agent field. */
  agentId?: string;
  unavailableReference?: boolean;
};

export type ProjectTemplateContents = TemplateContents & {
  starterTasks: StarterTaskDraft[];
};

export type SavedProjectTemplate = {
  id: string;
  name: string;
  revision: number;
  teamId: string | null;
  canManage: boolean;
  contents: ProjectTemplateContents;
};

/** Stable creation intent retained in a failed project draft for safe retry. */
export type ProjectTemplateApplication = {
  template: SavedProjectTemplate;
  creationId: string;
  /** Exact first request; recovery must not derive a new intent from edited fields. */
  request?: ApplyRequest;
};
/** Fill blanks through the shared template policy and retain blueprint order. */
export function fillProjectTemplate(
  current: TemplateContents,
  template: ProjectTemplateContents,
  availablePropertyIds: ReadonlySet<string>
): ProjectTemplateContents {
  return {
    ...fillTemplate(current, template, availablePropertyIds),
    starterTasks: structuredClone(template.starterTasks),
  };
}

/** Reject oversized or incomplete starter lists before a template save. */
export function validStarterTasks(tasks: readonly StarterTaskDraft[]): boolean {
  return (
    tasks.length <= MAX_STARTER_TASKS &&
    tasks.every(
      (task) =>
        Boolean(task.contents.title?.trim()) &&
        (task.assignee.kind !== 'person' || Boolean(task.assignee.userId))
    )
  );
}
/** Reordering never changes blueprint identities or the caller's array. */
export function moveStarterTask(
  tasks: readonly StarterTaskDraft[],
  key: string,
  direction: -1 | 1
): StarterTaskDraft[] {
  const next = [...tasks];
  const from = next.findIndex((task) => task.key === key);
  const to = from + direction;
  if (from < 0 || to < 0 || to >= next.length) return next;
  [next[from], next[to]] = [next[to], next[from]];
  return next;
}
