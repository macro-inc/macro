import type {
  RoutineTask,
  RoutineTemplate,
} from '@service-scheduled-action/generated/schemas';
import type { ScheduleDraft } from './draft';
import { knobValueProblem, withKnobValue } from './knobs';
import { draftSteps } from './routine-draft';
import type { StepDraft } from './routine-steps';
import type { RoutineTriggerDraft } from './routine-triggers';
import { withPickedItemsShared } from './template-draft';

/** The instructions of the Ask AI step at `index`, as the template wrote them. */
function agentInstructions(
  task: RoutineTask,
  index: number
): string | undefined {
  if (!('steps' in task))
    return index === 0 ? `${task.prompt}\n${task.user_prompt}` : undefined;
  const step = task.steps[index];
  return step?.type === 'agent' ? step.instructions : undefined;
}

/**
 * Which slot a trigger fills: its kind, and for an event trigger what it
 * watches. Triggers of one slot are told apart by their order.
 */
function triggerSlot(trigger: RoutineTriggerDraft): string {
  if (trigger.kind === 'schedule')
    return trigger.frequency === 'once' ? 'once' : 'schedule';
  return [
    'event',
    trigger.events.join(','),
    trigger.property?.definitionId ?? '',
  ].join(':');
}

/** Each trigger's slot and its place among the triggers of that slot. */
function slotKeys(triggers: readonly RoutineTriggerDraft[]): string[] {
  const seen = new Map<string, number>();
  return triggers.map((trigger) => {
    const slot = triggerSlot(trigger);
    const index = seen.get(slot) ?? 0;
    seen.set(slot, index + 1);
    return `${slot}#${index}`;
  });
}

/**
 * The template's new triggers. Each one the routine already has in the same
 * slot is taken as its owner set it (schedule, time zone, watched items,
 * condition), in the owner's order; the ones the update adds follow, a new
 * schedule in the owner's time zone. The owner's triggers whose slot the
 * update dropped go.
 */
function mergeTriggers(
  fresh: readonly RoutineTriggerDraft[],
  current: readonly RoutineTriggerDraft[]
): RoutineTriggerDraft[] {
  const freshKeys = slotKeys(fresh);
  const currentKeys = slotKeys(current);
  const offered = new Map(freshKeys.map((key, index) => [key, fresh[index]]));
  // Each kept trigger takes the new draft's id, which its references
  // point at.
  const kept = current.flatMap((trigger, index) => {
    const same = offered.get(currentKeys[index] ?? '');
    return same ? [{ ...trigger, id: same.id }] : [];
  });
  const zone = current.find(
    (trigger) => trigger.kind === 'schedule' && trigger.frequency !== 'once'
  );
  const added = fresh.flatMap((trigger, index) => {
    if (currentKeys.includes(freshKeys[index] ?? '')) return [];
    if (trigger.kind === 'schedule' && zone?.kind === 'schedule')
      return [{ ...trigger, timezone: zone.timezone }];
    return [trigger];
  });
  return [...kept, ...added];
}

/**
 * The template's new steps with the owner's values wherever the same slot
 * is still there: a code step's knob by the step's id and the knob's name
 * (when the value still fits it), and an Ask AI step by its place: its
 * agent always, and its instructions when `keepsInstructions` says the
 * author didn't change them.
 */
function mergeSteps(
  fresh: readonly StepDraft[],
  current: readonly StepDraft[],
  keepsInstructions: (index: number) => boolean
): StepDraft[] {
  return fresh.map((step, index) => {
    if (step.kind === 'agent') {
      const owned = current[index];
      if (owned?.kind !== 'agent') return step;
      return {
        ...step,
        target: owned.target,
        instructions: keepsInstructions(index)
          ? owned.instructions
          : step.instructions,
      };
    }
    const owned = current.find(
      (other) =>
        other.kind === 'code' &&
        other.output !== undefined &&
        other.output === step.output
    );
    if (owned?.kind !== 'code') return step;
    const knobs = owned.knobs.reduce((knobs, knob) => {
      const target = knobs.find((other) => other.name === knob.name);
      const fits =
        target?.type === knob.type &&
        knob.value !== null &&
        !knobValueProblem(target, knob.value);
      return fits ? withKnobValue(knobs, knob.name, knob.value) : knobs;
    }, step.knobs);
    return { ...step, knobs };
  });
}

/**
 * A routine made from a template, brought up to the template's new version
 * for its owner: `fresh` is the new version as the owner opens it
 * (`templateDraftFor`), `current` the routine as it is. The owner's values
 * stay wherever the new version still has the same slot (knobs, Ask AI
 * agents, triggers with their time zones and watched items, the name and
 * settings); what the new version adds keeps what `fresh` made of it, so a
 * value it couldn't fill in is still required. Slots the new version
 * dropped go with it. Without `previous` (the version the routine last
 * took) nothing tells whether the author changed an Ask AI step's
 * instructions or the description, so the new ones are taken.
 */
export function mergeTemplateUpdate(args: {
  fresh: ScheduleDraft;
  current: ScheduleDraft;
  routineId: string;
  version: number;
  template: RoutineTemplate;
  previous: RoutineTemplate | null;
  /** For what counts as filled: a one-time trigger already past isn't. */
  now: Date;
}): ScheduleDraft {
  const { fresh, current, template, previous } = args;
  const keepsInstructions = (index: number) => {
    if (!previous) return false;
    const before = agentInstructions(previous.task, index);
    return (
      before !== undefined && before === agentInstructions(template.task, index)
    );
  };
  const steps = mergeSteps(
    draftSteps(fresh),
    draftSteps(current),
    keepsInstructions
  );
  const [single] = steps;
  const withSteps: ScheduleDraft =
    fresh.steps === undefined && single?.kind === 'agent'
      ? { ...fresh, prompt: single.instructions, target: single.target }
      : { ...fresh, steps };
  const keepsDescription =
    previous !== null && previous.description === template.description;
  const { appearance: _appearance, ...rest } = withSteps;
  const merged: ScheduleDraft = {
    ...rest,
    id: args.routineId,
    name: current.name,
    runVisibility: current.runVisibility,
    description: keepsDescription ? current.description : fresh.description,
    dangerouslyOperateAsUser: current.dangerouslyOperateAsUser,
    triggers: mergeTriggers(fresh.triggers ?? [], current.triggers ?? []),
    template: fresh.template && { ...fresh.template, version: args.version },
  };
  // An item the owner picked once for every place of one of the author's
  // items fills the places of it the update adds, as a pick would.
  return withPickedItemsShared(fresh, merged, args.now);
}
