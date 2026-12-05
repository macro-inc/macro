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
import {
  type Knob,
  type KnobEntityType,
  knobFromWire,
  knobIsEmpty,
  withKnobValue,
} from './knobs';
import { draftSteps } from './routine-draft';
import { codeSteps } from './routine-steps';
import { routineAgentIdSchema } from './routine-target';
import {
  isSameUser,
  MENTION_PATTERN,
  MISSING_MENTION_BLOCK,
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
  /**
   * For an item to pick, which of the author's items it was: every place one
   * item appeared (knobs, mentions, watched items of the same kind) shares a
   * group, so it is one value to fill in. Opaque: never the item's id.
   */
  group?: string;
};

/**
 * The kind of item a place takes, the same for a knob, a mention and the
 * items a trigger watches, so one item is recognized wherever it appears.
 */
type ItemKind =
  | 'document'
  | 'channel'
  | 'folder'
  | 'project'
  | 'task'
  | 'email'
  | 'chat'
  | 'company'
  | 'contact'
  | 'database'
  | 'conversation'
  | 'call';

/** A knob's kind of item as an `ItemKind`; none for people. */
function knobItemKind(type: KnobEntityType): ItemKind | undefined {
  return match(type)
    .returnType<ItemKind | undefined>()
    .with('document', 'channel', 'task', 'chat', 'database', (kind) => kind)
    .with('project', () => 'folder')
    .with('initiative', () => 'project')
    .with('email_thread', () => 'email')
    .with('crm_company', () => 'company')
    .with('crm_contact', () => 'contact')
    .with('user', () => undefined)
    .exhaustive();
}

/** A mention's block name as an `ItemKind`. */
function mentionItemKind(blockName: string): ItemKind | undefined {
  return (
    match(blockName)
      .returnType<ItemKind | undefined>()
      // Every kind of document file, which a document knob also takes.
      .with(
        'md',
        'document',
        'pdf',
        'canvas',
        'code',
        'image',
        'write',
        'spreadsheet',
        'video',
        () => 'document'
      )
      .with(
        'channel',
        'task',
        'email',
        'chat',
        'company',
        'contact',
        'database',
        'call',
        (kind) => kind
      )
      .with('project', () => 'folder')
      .with('initiative', () => 'project')
      .with('agent', () => 'conversation')
      .otherwise(() => undefined)
  );
}

/** The block name a mention of an `ItemKind` takes. */
function mentionBlockName(kind: ItemKind): string {
  return match(kind)
    .with('document', () => 'md')
    .with('folder', () => 'project')
    .with('project', () => 'initiative')
    .with('conversation', () => 'agent')
    .otherwise((other) => other);
}

/** An event filter's items as an `ItemKind`, by its events' kind. */
function eventItemKind(event: string | undefined): ItemKind | undefined {
  return match(event?.split('.')[0])
    .returnType<ItemKind | undefined>()
    .with('channel', 'document', 'task', 'email', 'call', (kind) => kind)
    .otherwise(() => undefined);
}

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
    version: number;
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
  // Each item of the author's the viewer can't use, of one kind, is one value
  // to fill in wherever it appears.
  const groups = new Map<string, string>();
  const groupFor = (kind: ItemKind | undefined, id: string) => {
    if (!kind) return undefined;
    const key = `${kind}:${id}`;
    const existing = groups.get(key);
    if (existing) return existing;
    // Named by its kind, so a pick of another kind never fills it.
    const created = `${kind}#${groups.size + 1}`;
    groups.set(key, created);
    return created;
  };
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
          group: groupFor(mentionItemKind(mention.blockName), mention.id),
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
    const reference = (state: TemplateReferenceState, group?: string) =>
      add({ at, kind, label: knob.label, state, ...(group ? { group } : {}) });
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
      reference(
        'needs_pick',
        groupFor(knobItemKind(knob.value.type), knob.value.id)
      );
      return { ...knob, value: null };
    }
    reference('suggested');
    return knob;
  };

  // An id for a code step saved without one, unlike any other step's.
  const takenIds = new Set(
    'steps' in template.task
      ? template.task.steps.flatMap((step) =>
          step.type === 'code' && step.id ? [step.id] : []
        )
      : []
  );
  const unusedStepId = (index: number) => {
    let id = `step_${index + 1}`;
    while (takenIds.has(id)) id = `${id}_`;
    takenIds.add(id);
    return id;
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
        const stepId = code.id ?? unusedStepId(index);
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
            // All dropped: one item to pick, the same as the first of them
            // wherever else it appears.
            const dropped = ids.length ? undefined : filter.ids[0];
            const group = dropped
              ? groupFor(eventItemKind(filter.events[0]), dropped)
              : undefined;
            add({
              at,
              kind,
              label: kind,
              state: ids.length ? 'suggested' : 'needs_pick',
              ...(group ? { group } : {}),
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
      version: template.version,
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
  /** The first field that takes it, which the list shows. */
  field: string;
  /** Every field that takes it: one item in several places is one value. */
  fields: string[];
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
  const places = template.references
    .filter((reference) => reference.state === 'needs_pick')
    .flatMap((reference) =>
      missingFields(draft, reference, now).map((field) => ({
        reference,
        field,
      }))
    );
  // One item in several places is one value, named by the place that says
  // best what to pick (a knob or a trigger before a mention).
  const missing: MissingValue[] = [];
  for (const place of places) {
    const group = place.reference.group;
    const same = group
      ? missing.find((value) => value.reference.group === group)
      : undefined;
    if (same) {
      same.fields.push(place.field);
      if (same.reference.at.part === 'mention')
        same.reference = place.reference;
      continue;
    }
    missing.push({
      reference: place.reference,
      field: place.field,
      fields: [place.field],
      ...(place.reference.at.part === 'agent'
        ? {
            step:
              draftSteps(draft).findIndex((step) => step.id === place.field) +
              1,
          }
        : {}),
    });
  }
  for (const value of missing) value.field = value.fields[0] ?? value.field;
  const fields = (part: TemplateReferenceAt['part'][]) =>
    places
      .filter((place) => part.includes(place.reference.at.part))
      .map((place) => place.field);
  // Every value the template sets: each knob, and each other reference.
  const knobs = codeSteps(draftSteps(draft)).reduce(
    (count, step) => count + step.knobs.length,
    0
  );
  const others = template.references.filter(
    (reference) => reference.at.part !== 'knob'
  ).length;
  // Values the template couldn't fill in, filled in by the viewer or not,
  // each item once.
  const asked = template.references.filter(
    (reference) => reference.state === 'needs_pick'
  );
  const askedValues = new Set(
    asked.map((reference, index) => reference.group ?? `place-${index}`)
  ).size;
  return {
    total: knobs + others - (asked.length - askedValues),
    asked: askedValues,
    missing,
    triggers: fields(['trigger_scope', 'trigger_property', 'once']),
    knobs: fields(['knob']),
    agents: fields(['agent']),
  };
}

/** The item filled into one place of a group, when it has one. */
function filledItem(
  draft: ScheduleDraft,
  reference: TemplateReference
): string | undefined {
  return (
    match(reference.at)
      .with({ part: 'knob' }, (at) => {
        const knob = knobAt(draft, at);
        return knob?.type === 'entity' ? knob.value?.id : undefined;
      })
      .with({ part: 'trigger_scope' }, (at) => {
        const trigger = draftTrigger(draft, at);
        return trigger?.kind === 'event' ? trigger.ids?.[0] : undefined;
      })
      // A mention typed in its place names no item this can follow.
      .otherwise(() => undefined)
  );
}

/** `draft` with `item` filled into one place of a group. */
function withItemAt(
  draft: ScheduleDraft,
  reference: TemplateReference,
  item: string,
  kind: ItemKind
): ScheduleDraft {
  return match(reference.at)
    .with({ part: 'knob' }, (at) => {
      const step = codeSteps(draftSteps(draft)).find(
        (candidate) => candidate.output === at.step
      );
      const knob = step?.knobs.find((candidate) => candidate.name === at.knob);
      const type =
        knob?.type === 'entity'
          ? knob.entity_types.find((option) => knobItemKind(option) === kind)
          : undefined;
      if (!step || !type) return draft;
      return {
        ...draft,
        steps: draft.steps?.map((candidate) =>
          candidate === step
            ? {
                ...step,
                knobs: withKnobValue(step.knobs, at.knob, { type, id: item }),
              }
            : candidate
        ),
      };
    })
    .with({ part: 'trigger_scope' }, (at) => {
      const trigger = draftTrigger(draft, at);
      if (trigger?.kind !== 'event') return draft;
      return {
        ...draft,
        triggers: draft.triggers?.map((candidate) =>
          candidate === trigger ? { ...trigger, ids: [item] } : candidate
        ),
      };
    })
    .with({ part: 'mention' }, (at) => {
      const mention = `<m-document-mention>${JSON.stringify({
        documentId: item,
        documentName: '',
        blockName: mentionBlockName(kind),
      })}</m-document-mention>`;
      // Matched by its id: the editor may write the tag back differently.
      const fill = (text: string) =>
        text.replace(MENTION_PATTERN, (tag, tagKind: string, json: string) => {
          const parsed = parseMention(tagKind, json);
          return parsed?.kind === 'item' &&
            parsed.blockName === MISSING_MENTION_BLOCK &&
            parsed.id === at.id
            ? mention
            : tag;
        });
      return {
        ...draft,
        prompt: fill(draft.prompt),
        steps: draft.steps?.map((step) =>
          step.kind === 'agent'
            ? { ...step, instructions: fill(step.instructions) }
            : step
        ),
      };
    })
    .otherwise(() => draft);
}

/** The kind of item a group's places take, from one of them. */
function groupKind(draft: ScheduleDraft, reference: TemplateReference) {
  return match(reference.at)
    .with({ part: 'knob' }, (at) => {
      const knob = knobAt(draft, at);
      return knob?.type === 'entity' && knob.value
        ? knobItemKind(knob.value.type)
        : undefined;
    })
    .with({ part: 'trigger_scope' }, (at) => {
      const trigger = draftTrigger(draft, at);
      return trigger?.kind === 'event'
        ? eventItemKind(trigger.events[0])
        : undefined;
    })
    .otherwise(() => undefined);
}

/**
 * An edit to a template draft, with each item the viewer just picked in one
 * place filled into every other place the same author item was, still empty:
 * one item is one value to pick.
 */
export function withPickedItemsShared(
  before: ScheduleDraft,
  after: ScheduleDraft,
  now: Date
): ScheduleDraft {
  const template = after.template;
  if (!template) return after;
  let next = after;
  const grouped = template.references.filter(
    (reference) => reference.state === 'needs_pick' && reference.group
  );
  for (const source of grouped) {
    // Picked by this edit: missing before, filled now.
    const wasMissing = missingFields(before, source, now).length > 0;
    const item = filledItem(next, source);
    if (!wasMissing || !item) continue;
    const kind = groupKind(next, source);
    // Only an item of the group's own kind fills its other places.
    if (!kind || !source.group?.startsWith(`${kind}#`)) continue;
    for (const place of grouped) {
      if (place === source || place.group !== source.group) continue;
      if (!missingFields(next, place, now).length) continue;
      next = withItemAt(next, place, item, kind);
    }
  }
  return next;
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
