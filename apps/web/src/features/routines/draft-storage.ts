import { deepEqual } from '@core/util/compareUtils';
import type { RoutineSubRoutine } from '@service-scheduled-action/generated/schemas';
import { z } from 'zod';
import { APPEARANCE_COLORS } from '../entity-appearance/core/appearance';
import type { ScheduleDraft } from './core/draft';
import { stepDraftSchema } from './core/routine-steps';
import { draftTargetSchema, routineModelSchema } from './core/routine-target';
import { routineTriggerSchema } from './core/routine-triggers';

const STORAGE_KEY = 'routine-composer-draft';

/**
 * Which draft: none for a new routine's, a shared template's opened as a
 * new routine, or a template's new version opened to update the routine
 * that was made from it.
 */
export type RoutineDraftSlot = {
  templateId: string;
  update?: { routineId: string; version: number };
};

/** The slot a draft belongs in. */
export function draftSlot(draft: ScheduleDraft): RoutineDraftSlot | undefined {
  const template = draft.template;
  if (!template) return undefined;
  // A new routine's draft has no id; an update's is the routine's.
  if (template.version === undefined || !draft.id)
    return { templateId: template.id };
  return {
    templateId: template.id,
    update: { routineId: draft.id, version: template.version },
  };
}

/**
 * Where a draft is kept: a new routine's in one place, a shared template's
 * opened as a new routine under the template's id, and a routine's update
 * under the routine's id, so none overwrites another and a plain new routine
 * never comes back as one made from a template.
 */
function storageKey(slot: RoutineDraftSlot | undefined) {
  if (!slot) return STORAGE_KEY;
  if (slot.update) return `${STORAGE_KEY}:update:${slot.update.routineId}`;
  return `${STORAGE_KEY}:template:${slot.templateId}`;
}
// A new routine is built on its own page, which someone may leave and come
// back to; its draft lasts a day, and logging out clears it.
const EXPIRY_TIME_MS = 24 * 60 * 60 * 1000;

const draftFields = {
  id: z.string().optional(),
  triggers: z.array(routineTriggerSchema).max(16).optional(),
  steps: z.array(stepDraftSchema).optional(),
  // As the scheduler stored them, which checks them again on save.
  subRoutines: z
    .array(
      z.custom<RoutineSubRoutine>(
        (value) => typeof value === 'object' && value !== null
      )
    )
    .max(32)
    .optional(),
  subRoutineProblems: z
    .array(
      z.object({
        index: z.number(),
        problems: z.array(z.string()),
        sub_routine: z.string().optional(),
      })
    )
    .max(64)
    .optional(),
  name: z.string(),
  prompt: z.string(),
  frequency: z.enum(['week', 'month', 'once']),
  // Incomplete schedule inputs are valid drafts, even before they can be submitted.
  time: z.string(),
  onceAt: z.string().optional(),
  timezone: z.string().optional(),
  daysOfWeek: z.array(z.string()),
  dayOfMonth: z.string(),
  // Older clients saved routine activation with the draft.
  enabled: z.boolean().optional(),
  runVisibility: z.enum(['listed', 'unlisted']).optional(),
  description: z.string().optional(),
  suggestionId: z.string().optional(),
  // Only for a routine opened from a shared template.
  template: z
    .strictObject({
      id: z.string(),
      author: z.string(),
      updatedAt: z.string(),
      references: z
        .array(
          z.strictObject({
            at: z.discriminatedUnion('part', [
              z.strictObject({
                part: z.literal('trigger_property'),
                filter: z.number(),
                trigger: z.string().optional(),
              }),
              z.strictObject({
                part: z.literal('knob'),
                step: z.string(),
                knob: z.string(),
              }),
              z.strictObject({
                part: z.literal('mention'),
                step: z.number(),
                id: z.string(),
              }),
              z.strictObject({
                part: z.literal('trigger_scope'),
                filter: z.number(),
                trigger: z.string().optional(),
              }),
              z.strictObject({
                part: z.literal('once'),
                trigger: z.number(),
                id: z.string().optional(),
              }),
              z.strictObject({
                part: z.literal('agent'),
                step: z.number(),
                stepId: z.string().optional(),
              }),
              z.strictObject({ part: z.literal('time_zone') }),
            ]),
            kind: z.string(),
            label: z.string(),
            state: z.enum(['yours', 'suggested', 'needs_pick']),
            group: z.string().optional(),
          })
        )
        .max(200),
      version: z.number().int().nonnegative().optional(),
    })
    .optional(),
  dangerouslyOperateAsUser: z.boolean().optional(),
  // What AI created while drafting; drafts from before have none.
  created: z
    .array(
      z.strictObject({
        entityType: z.string(),
        entityId: z.string(),
        used: z.boolean(),
      })
    )
    .max(64)
    .optional(),
  // The look AI picked for a drafted routine; drafts from before have none.
  appearance: z
    .strictObject({
      icon: z
        .discriminatedUnion('kind', [
          z.strictObject({ kind: z.literal('macro'), name: z.string() }),
          z.strictObject({ kind: z.literal('emoji'), value: z.string() }),
        ])
        .nullish(),
      color: z.enum(APPEARANCE_COLORS).nullish(),
    })
    .optional(),
  // Drafts saved before routines took apps have none.
  apps: z
    .array(z.strictObject({ app_slug: z.string(), server_name: z.string() }))
    .max(64)
    .default([]),
};

const draftSchema = z
  .union([
    z.strictObject({ ...draftFields, target: draftTargetSchema }),
    z
      .strictObject({ ...draftFields, model: routineModelSchema })
      .transform(({ model, ...fields }) => ({
        ...fields,
        target: { kind: 'model' as const, model },
      })),
  ])
  .transform((draft): ScheduleDraft => draft);

const storedDraftSchema = z.object({
  draft: draftSchema,
  timestamp: z.number().nonnegative(),
});

export function saveRoutineComposerDraft(draft: ScheduleDraft): void {
  try {
    const payload = { draft, timestamp: Date.now() };
    localStorage.setItem(storageKey(draftSlot(draft)), JSON.stringify(payload));
  } catch (error) {
    console.warn('Failed to save routine composer draft:', error);
  }
}

/**
 * A new routine's draft, or with `slot` the one opened from that template or
 * updating that routine. An update's draft for an older version is dropped.
 */
export function loadRoutineComposerDraft(
  slot?: RoutineDraftSlot
): ScheduleDraft | null {
  try {
    const stored = localStorage.getItem(storageKey(slot));
    if (!stored) return null;

    const payload = storedDraftSchema.safeParse(JSON.parse(stored));
    if (
      !payload.success ||
      Date.now() - payload.data.timestamp > EXPIRY_TIME_MS ||
      !deepEqual(draftSlot(payload.data.draft), slot)
    ) {
      clearRoutineComposerDraft(slot);
      return null;
    }
    return payload.data.draft;
  } catch (error) {
    console.warn('Failed to load routine composer draft:', error);
    clearRoutineComposerDraft(slot);
    return null;
  }
}

export function clearRoutineComposerDraft(slot?: RoutineDraftSlot): void {
  try {
    localStorage.removeItem(storageKey(slot));
  } catch (error) {
    console.warn('Failed to clear routine composer draft:', error);
  }
}

/**
 * Where a page opened from a template starts: the draft left there before,
 * unless the template has been shared again since, else the template's own.
 */
export function loadTemplateComposerDraft(
  template: ScheduleDraft
): ScheduleDraft {
  const saved = loadRoutineComposerDraft(draftSlot(template));
  return saved && saved.template?.updatedAt === template.template?.updatedAt
    ? saved
    : template;
}
