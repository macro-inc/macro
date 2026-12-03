import type {
  ActionConfiguration,
  ActionTrigger,
  AgentTask,
  EntityAppearance,
  EventFilterProperty,
  RoutineStep,
  RoutineTask,
  RoutineTemplate,
  RoutineTrigger,
} from '@service-scheduled-action/generated/schemas';
import { match } from 'ts-pattern';
import { DEFAULT_RUN_VISIBILITY, type ScheduleDraft } from './draft';
import { type Knob, knobFromWire, knobIsEmpty } from './knobs';
import { draftSteps } from './routine-draft';
import { codeSteps } from './routine-steps';
import { routineAgentIdSchema } from './routine-target';
import {
  isSameUser,
  MENTION_PATTERN,
  missingMention,
  missingMentionIds,
  parseMention,
  routineTexts,
} from './template';

/**
 * How one of the author's references reads for the person opening their
 * template: it named the author and now names them (`yours`), it is the
 * author's and they can use it (`suggested`), or they can't use it and must
 * pick their own (`needs_pick`).
 */
type TemplateReferenceState = 'yours' | 'suggested' | 'needs_pick';

/**
 * Where a reference sits: a code step's knob (by the step's id), a mention in
 * an Ask AI step (by the step's index), an event filter's items, a once
 * trigger's time, or the schedules' time zone.
 */
export type TemplateReferenceAt =
  | { part: 'knob'; step: string; knob: string }
  | { part: 'mention'; step: number; id: string }
  // `trigger` is the draft trigger it became, once the draft is built, so
  // removing another trigger doesn't move it.
  | { part: 'trigger_scope'; filter: number; trigger?: string }
  | { part: 'trigger_property'; filter: number; trigger?: string }
  // `trigger` counts the template's once triggers; `id` is the draft trigger.
  | { part: 'once'; trigger: number; id?: string }
  // `stepId` is the draft step it became, once the draft is built.
  | { part: 'agent'; step: number; stepId?: string }
  | { part: 'time_zone' };

export type TemplateReference = {
  at: TemplateReferenceAt;
  /** What it names: a knob's item kind, `user`, `channel`, `time`… */
  kind: string;
  /** A knob's label, or a mention's name; the item's kind for one to pick. */
  label: string;
  state: TemplateReferenceState;
};

/**
 * A template opened by one person: the routine as it would be created for
 * them, and each place it differs from the author's or holds the author's.
 * The browser builds it (`templateDraftFor`) from the template and what the
 * viewer can open.
 */
export type TemplateDraft = {
  template: {
    id: string;
    author: string;
    name: string;
    description: string;
    appearance: EntityAppearance;
    active_count: number;
    updated_at: string;
  };
  routine: ActionConfiguration;
  references: TemplateReference[];
};

/** Who opens the template. */
export type TemplateViewer = {
  userId: string;
  email: string;
  displayName?: string;
  timezone: string;
};

/**
 * The template as a routine for `viewer`: the author's mentions and person
 * knobs name the viewer, schedules run in their time zone, items and agents
 * they can't use are emptied for them to pick (mentions become placeholders
 * named by kind), and everything else stays as the author had it.
 * `access` says whether they can open each item by id; an item missing from
 * it stays, and Create's own checks refuse it if it can't be used.
 */
export function templateDraftFor(args: {
  template: RoutineTemplate;
  viewer: TemplateViewer;
  access: ReadonlyMap<string, boolean>;
  /**
   * The agents the viewer can run an Ask AI step on, by bot id; undefined
   * when they couldn't be read, which keeps the author's (Create's own
   * checks refuse one the viewer can't use).
   */
  agents: ReadonlySet<string> | undefined;
  /** The trigger's time, for a once trigger already past. */
  now: Date;
}): TemplateDraft {
  const { template, viewer, access } = args;
  const references: TemplateReference[] = [];
  const add = (reference: TemplateReference) => {
    const key = JSON.stringify(reference.at);
    if (!references.some((other) => JSON.stringify(other.at) === key))
      references.push(reference);
  };

  const viewerMention = JSON.stringify({
    userId: viewer.userId,
    email: viewer.email,
    displayName: viewer.displayName,
  });
  // Each item of the author's the viewer can't open gets one placeholder,
  // named by its kind only, wherever it is mentioned.
  const placeholders = new Map<string, string>();
  const placeholderFor = (id: string) => {
    const existing = placeholders.get(id);
    if (existing) return existing;
    const created = `missing-${placeholders.size + 1}`;
    placeholders.set(id, created);
    return created;
  };
  const fillText = (step: number) => (text: string) =>
    text.replace(MENTION_PATTERN, (tag, kind: string, json: string) => {
      const mention = parseMention(kind, json);
      if (!mention) return tag;
      const at = { part: 'mention' as const, step, id: mention.id };
      if (mention.kind === 'user') {
        const yours = isSameUser(mention, template.author);
        add({
          at,
          kind: 'user',
          label: mention.label,
          state: yours ? 'yours' : 'suggested',
        });
        return yours
          ? `<m-user-mention>${viewerMention}</m-user-mention>`
          : tag;
      }
      const kindName =
        mention.blockName === 'md' ? 'document' : mention.blockName;
      if (access.get(mention.id) === false) {
        const placeholder = placeholderFor(mention.id);
        add({
          at: { ...at, id: placeholder },
          kind: kindName,
          label: kindName,
          state: 'needs_pick',
        });
        return missingMention(placeholder, kindName);
      }
      add({ at, kind: kindName, label: mention.label, state: 'suggested' });
      return tag;
    });

  // Whether the Ask AI step at `step` keeps the author's agent: one the
  // viewer's own agent picker offers.
  const usableAgent = (botId: string, step: number) => {
    const usable = args.agents?.has(botId) ?? true;
    add({
      at: { part: 'agent', step },
      kind: 'agent',
      label: 'agent',
      state: usable ? 'suggested' : 'needs_pick',
    });
    return usable;
  };

  const fillKnob = (stepId: string, knob: Knob): Knob => {
    if (knob.type !== 'entity') return knob;
    const at = { part: 'knob' as const, step: stepId, knob: knob.name };
    const kind = knob.value?.type ?? knob.entity_types[0] ?? 'item';
    const reference = (state: TemplateReferenceState) =>
      add({ at, kind, label: knob.label, state });
    // An item the author left unpicked must be picked too: saving refuses an
    // entity knob with no item (the scheduler's TargetValidation).
    if (!knob.value) {
      reference('needs_pick');
      return knob;
    }
    if (knob.value.type === 'user') {
      const yours = isSameUser({ id: knob.value.id }, template.author);
      reference(yours ? 'yours' : 'suggested');
      return yours
        ? { ...knob, value: { type: 'user', id: viewer.userId } }
        : knob;
    }
    if (access.get(knob.value.id) === false) {
      reference('needs_pick');
      return { ...knob, value: null };
    }
    reference('suggested');
    return knob;
  };

  const fillStep = (step: RoutineStep, index: number): RoutineStep =>
    match(step)
      .returnType<RoutineStep>()
      .with({ type: 'agent' }, (agent) => {
        const filled = {
          ...agent,
          instructions: fillText(index)(agent.instructions),
        };
        if (!agent.agent) return filled;
        // An agent the viewer can't run is emptied for them to pick; its
        // model override goes with it.
        if (usableAgent(agent.agent.bot_id, index)) return filled;
        const { model: _model, ...rest } = filled;
        return { ...rest, agent: { bot_id: '' } };
      })
      .with({ type: 'code' }, (code) => {
        // A step saved without an id gets one, so its knobs can be found
        // again on the draft (saving keeps a valid id).
        const stepId = code.id ?? `step_${index + 1}`;
        return {
          ...code,
          id: stepId,
          knobs: code.knobs?.map((knob) =>
            fillKnob(stepId, knobFromWire(knob))
          ),
        };
      })
      .exhaustive();

  const singleAgent = (task: AgentTask) => {
    const filled = {
      ...task,
      prompt: fillText(0)(task.prompt),
      user_prompt: fillText(0)(task.user_prompt),
    };
    if (!task.agent || usableAgent(task.agent.bot_id, 0)) return filled;
    return { ...filled, agent: { bot_id: '' }, model: null };
  };
  const task: RoutineTask =
    'steps' in template.task
      ? { ...template.task, steps: template.task.steps.map(fillStep) }
      : singleAgent(template.task);

  // A task property filter's values the viewer can't open are dropped; with
  // none left it must be picked again (empty would mean any value).
  const fillProperty = (
    property: EventFilterProperty | null | undefined,
    filter: number
  ) => {
    if (!property?.values?.length) return property;
    const values = property.values.filter((id) => access.get(id) !== false);
    add({
      at: { part: 'trigger_property', filter },
      kind: 'property',
      label: 'property',
      state: values.length ? 'suggested' : 'needs_pick',
    });
    return values.length === property.values.length
      ? property
      : { ...property, values };
  };

  let filters = 0;
  let onces = 0;
  const fillTrigger = (trigger: RoutineTrigger): RoutineTrigger =>
    match(trigger)
      .returnType<RoutineTrigger>()
      .with({ type: 'cron' }, (cron) => {
        add({
          at: { part: 'time_zone' },
          kind: 'time_zone',
          label: viewer.timezone,
          state: 'yours',
        });
        return { ...cron, timezone: viewer.timezone };
      })
      .with({ type: 'once' }, (once) => {
        const index = onces++;
        const past = new Date(once.at).getTime() <= args.now.getTime();
        add({
          at: { part: 'once', trigger: index },
          kind: 'time',
          label: 'time',
          state: past ? 'needs_pick' : 'suggested',
        });
        return once;
      })
      .with({ type: 'events' }, (events) => {
        return {
          ...events,
          filters: events.filters.map((filter) => {
            const index = filters++;
            const property = fillProperty(filter.property, index);
            const filled = property ? { ...filter, property } : filter;
            if (!filter.ids?.length) return filled;
            const ids = filter.ids.filter((id) => access.get(id) !== false);
            const at = { part: 'trigger_scope' as const, filter: index };
            const kind = filter.events[0]?.split('.')[0] ?? 'item';
            add({
              at,
              kind,
              label: kind,
              state: ids.length ? 'suggested' : 'needs_pick',
            });
            return { ...filled, ids };
          }),
        };
      })
      .exhaustive(() => trigger);

  const trigger: ActionTrigger =
    template.trigger.type === 'multiple'
      ? {
          ...template.trigger,
          triggers: template.trigger.triggers.map(fillTrigger),
        }
      : fillTrigger(template.trigger);
  return {
    template: {
      id: template.id,
      author: template.author,
      name: template.name,
      description: template.description,
      appearance: template.appearance,
      active_count: template.active_count,
      updated_at: template.updated_at,
    },
    routine: {
      name: template.name,
      kind: 'Agent',
      enabled: true,
      run_visibility: DEFAULT_RUN_VISIBILITY,
      trigger,
      task,
      ...(template.description ? { description: template.description } : {}),
    },
    references,
  };
}

/** A knob of the draft by where a template reference put it. */
function knobAt(
  draft: ScheduleDraft,
  at: { step: string; knob: string }
): Knob | undefined {
  return codeSteps(draftSteps(draft))
    .find((step) => step.output === at.step)
    ?.knobs.find((knob) => knob.name === at.knob);
}

/** The draft's event triggers, in the order the template's filters had them. */
function eventTriggers(draft: ScheduleDraft) {
  return (draft.triggers ?? []).filter((trigger) => trigger.kind === 'event');
}

/** The draft's one-time schedules, in the order the template had them. */
function onceTriggers(draft: ScheduleDraft) {
  return (draft.triggers ?? []).filter(
    (trigger) => trigger.kind === 'schedule' && trigger.frequency === 'once'
  );
}

/** The draft trigger an event filter became; none once the viewer removed it. */
function draftTrigger(
  draft: ScheduleDraft,
  at: { filter: number; trigger?: string }
) {
  return at.trigger === undefined
    ? eventTriggers(draft)[at.filter]
    : draft.triggers?.find((trigger) => trigger.id === at.trigger);
}

/**
 * The references with each event filter's tied to the draft trigger it
 * became, and each Ask AI step's to the draft step, for a draft just built
 * from the template in order.
 */
export function withDraftIds(
  draft: ScheduleDraft,
  references: readonly TemplateReference[]
): TemplateReference[] {
  const events = eventTriggers(draft);
  const onces = onceTriggers(draft);
  const steps = draftSteps(draft);
  return references.map((reference) => {
    const at = reference.at;
    if (at.part === 'trigger_scope' || at.part === 'trigger_property')
      return { ...reference, at: { ...at, trigger: events[at.filter]?.id } };
    if (at.part === 'once')
      return { ...reference, at: { ...at, id: onces[at.trigger]?.id } };
    if (at.part === 'agent')
      return { ...reference, at: { ...at, stepId: steps[at.step]?.id } };
    return reference;
  });
}

/** The draft step an Ask AI step became; none once the viewer removed it. */
function draftStep(
  draft: ScheduleDraft,
  at: { step: number; stepId?: string }
) {
  const steps = draftSteps(draft);
  if (at.stepId === undefined) return steps[at.step];
  // A routine left with only its Ask AI step keeps it in the simple form,
  // under another id; a routine has one Ask AI step at most.
  return (
    steps.find((step) => step.id === at.stepId) ??
    (draft.steps === undefined ? steps[0] : undefined)
  );
}

/**
 * A value a template draft still needs: one of the author's items the viewer
 * can't use, emptied for them to fill in. `field` is the page's key for the
 * field that takes it (`data-missing-field`).
 */
export type MissingValue = {
  reference: TemplateReference;
  field: string;
  /** For an Ask AI step's agent, the step's number on the page. */
  step?: number;
};

/** The fields a template draft still needs, each once. */
function missingFields(
  draft: ScheduleDraft,
  reference: TemplateReference,
  now: Date
): string[] {
  return match(reference.at)
    .with({ part: 'knob' }, (at) => {
      const current = knobAt(draft, at);
      // A knob whose step was removed needs nothing any more.
      return current && knobIsEmpty(current) ? [`${at.step}:${at.knob}`] : [];
    })
    .with({ part: 'trigger_scope' }, (at) => {
      const trigger = draftTrigger(draft, at);
      return trigger?.kind === 'event' && trigger.ids?.length === 0
        ? [trigger.id]
        : [];
    })
    .with({ part: 'trigger_property' }, (at) => {
      const trigger = draftTrigger(draft, at);
      return trigger?.kind === 'event' &&
        trigger.property &&
        !trigger.property.values.length
        ? [trigger.id]
        : [];
    })
    .with({ part: 'once' }, (at) => {
      const trigger =
        at.id === undefined
          ? onceTriggers(draft)[at.trigger]
          : draft.triggers?.find((item) => item.id === at.id);
      return trigger?.kind === 'schedule' &&
        trigger.frequency === 'once' &&
        !(new Date(trigger.onceAt).getTime() > now.getTime())
        ? [trigger.id]
        : [];
    })
    .with({ part: 'mention' }, (at) =>
      routineTexts(draft).some((text) =>
        missingMentionIds(text).includes(at.id)
      )
        ? [at.id]
        : []
    )
    .with({ part: 'agent' }, (at) => {
      const step = draftStep(draft, at);
      // Emptied, the step names no agent the scheduler would accept.
      return step?.kind === 'agent' &&
        step.target.kind === 'agent' &&
        !routineAgentIdSchema.safeParse(step.target.agentId).success
        ? [step.id]
        : [];
    })
    .with({ part: 'time_zone' }, () => [])
    .exhaustive();
}

/**
 * What a template draft still needs before it can be created: each value the
 * viewer must fill in because the author's can't be used for them, with the
 * trigger ids and knobs (`<step output>:<knob>`) that show red. Everything
 * else the template filled in is taken as it is.
 */
export function templateReview(draft: ScheduleDraft, now: Date) {
  const template = draft.template;
  if (!template) return undefined;
  const missing = template.references
    .filter((reference) => reference.state === 'needs_pick')
    .flatMap((reference) =>
      missingFields(draft, reference, now).map(
        (field): MissingValue =>
          reference.at.part === 'agent'
            ? {
                reference,
                field,
                step:
                  draftSteps(draft).findIndex((step) => step.id === field) + 1,
              }
            : { reference, field }
      )
    );
  const fields = (part: TemplateReferenceAt['part'][]) =>
    missing
      .filter((value) => part.includes(value.reference.at.part))
      .map((value) => value.field);
  // Every value the template sets: each knob, and each other reference.
  const knobs = codeSteps(draftSteps(draft)).reduce(
    (count, step) => count + step.knobs.length,
    0
  );
  const others = template.references.filter(
    (reference) => reference.at.part !== 'knob'
  ).length;
  return {
    total: knobs + others,
    // Values the template couldn't fill in, filled in by the viewer or not.
    asked: template.references.filter(
      (reference) => reference.state === 'needs_pick'
    ).length,
    missing,
    triggers: fields(['trigger_scope', 'trigger_property', 'once']),
    knobs: fields(['knob']),
    agents: fields(['agent']),
  };
}

/** Something opening a template waits for: unanswered, failed, or its answer. */
export type TemplateLookup<T> = 'pending' | 'failed' | T;

/** A lookup's answer for `templateDraftFor`; undefined when it failed. */
export function lookupValue<T>(lookup: TemplateLookup<T>): T | undefined {
  return lookup === 'pending' || lookup === 'failed' ? undefined : lookup;
}

/**
 * Where opening a template stands: still loading until the template and
 * every lookup the draft needs have answered, then ready, or unable to open
 * it when no draft could be built from what came back.
 */
export function templateOpenState(inputs: {
  template: unknown;
  viewer: unknown;
  access: unknown;
  agents: TemplateLookup<unknown>;
  draft: unknown;
}): 'loading' | 'ready' | 'cannot_open' {
  const answered =
    inputs.template !== undefined &&
    inputs.viewer !== undefined &&
    inputs.access !== undefined &&
    inputs.agents !== 'pending';
  if (!answered) return 'loading';
  return inputs.draft === undefined ? 'cannot_open' : 'ready';
}
