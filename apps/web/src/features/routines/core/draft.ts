import type {
  RoutineSubRoutine,
  StepProblem,
} from '@service-scheduled-action/generated/schemas';
import type { EntityAppearance } from '../../entity-appearance/core/appearance';
import type { StepDraft } from './routine-steps';
import type { RoutineTarget } from './routine-target';
import type { RoutineTriggerDraft } from './routine-triggers';
import type { TemplateReference } from './template-draft';

/** A catalog app, as stored on the routine's task. */
export type RoutineApp = { app_slug: string; server_name: string };

export type ScheduleFrequency = 'week' | 'month' | 'once';

/**
 * Whether a routine's runs appear in Home and the Agents list. Unlisted runs
 * stay in the routine's history, and Agents shows them on request.
 */
export type RunVisibility = 'listed' | 'unlisted';

/** Runs start unlisted, so a routine that runs often buries nothing. */
export const DEFAULT_RUN_VISIBILITY: RunVisibility = 'unlisted';

/**
 * Something AI created while drafting a routine, such as a database, and
 * whether the routine uses it. One it doesn't use was made for nothing, or
 * is the routine's own work done early.
 */
export type CreatedRoutineItem = {
  entityType: string;
  entityId: string;
  used: boolean;
};

/** Where a new routine opened from someone's shared template came from. */
export type DraftTemplate = {
  /** The template's id: the routine it was shared from. */
  id: string;
  /** Who shared it. */
  author: string;
  /** When the template was last shared: a newer one replaces this draft. */
  updatedAt: string;
  /** Each place the draft differs from the author's routine or holds theirs. */
  references: TemplateReference[];
  /**
   * The template version the draft was built from: what activating it
   * records, or what an existing routine (the draft's `id`) is brought up
   * to. Absent on drafts saved before it was kept.
   */
  version?: number;
};

export type ScheduleDraft = {
  id?: string;
  /**
   * What AI created for the routine while drafting it. These exist whether
   * or not the routine is created, so the new routine's page lists them.
   */
  created?: CreatedRoutineItem[];
  triggers?: RoutineTriggerDraft[];
  enabled?: boolean;
  /** Absent from drafts saved before the setting existed. */
  runVisibility?: RunVisibility;
  name: string;
  /** What the routine is for; absent from drafts saved before descriptions. */
  description?: string;
  /**
   * The icon and colour AI picked for a drafted routine, which creating it
   * saves. Absent otherwise: a saved routine's look is its own.
   */
  appearance?: EntityAppearance;
  /** The routine suggestion a new routine starts from, recorded on save. */
  suggestionId?: string;
  /**
   * The shared template a new routine starts from: creating it activates
   * the template. For an existing routine being brought up to a new version
   * of its template, that template (with the `version`). Absent for every
   * other routine.
   */
  template?: DraftTemplate;
  prompt: string;
  /**
   * Instructions a single agent routine written through the API stores ahead
   * of `prompt`. Kept as they are, and joined to `prompt` if steps are added.
   */
  basePrompt?: string;
  frequency: ScheduleFrequency;
  time: string;
  /** Day-of-week values using the cron crate's 1-7 numbering (1=Sun). */
  daysOfWeek: string[];
  /** 1-31 day-of-month when frequency === "month". */
  dayOfMonth: string;
  target: RoutineTarget;
  /** Apps every run requires, added to the target's own. Each must be connected. */
  apps: RoutineApp[];
  /**
   * Whether code steps write as the owner, with no Agent badge, instead of as
   * the agent. Ask AI steps stay the agent's. Absent means off.
   */
  dangerouslyOperateAsUser?: boolean;
  /**
   * The routine's program. Absent for a single agent routine, which keeps its
   * instructions in `prompt` and its model or agent in `target`.
   */
  steps?: StepDraft[];
  /**
   * The routines its runs spawn, defined on its program. Saving sends them
   * back as they are: an update that leaves them out deletes them.
   */
  subRoutines?: RoutineSubRoutine[];
  /**
   * Type-checker problems drafting left on sub-routines' code steps, by
   * definition id and step index, until the routine is drafted again. Never
   * saved.
   */
  subRoutineProblems?: StepProblem[];
  onceAt?: string;
  timezone?: string;
};
