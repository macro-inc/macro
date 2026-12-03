import type {
  ActionConfiguration,
  ActionTrigger,
  EntityAppearance,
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
} from './knobs';
import { draftSteps } from './routine-draft';
import { codeSteps, type StepDraft } from './routine-steps';
import {
  isSameUser,
  MENTION_PATTERN,
  parseMention,
  routineTexts,
} from './template';

/**
 * How one of the author's references reads for the person opening their
 * template: it named the author and now names them (`yours`), it is the
 * author's and they can use it (`suggested`), they can't use it and must pick
 * their own (`needs_pick`), or it was removed (`left_out`).
 */
export type TemplateReferenceState =
  | 'yours'
  | 'suggested'
  | 'needs_pick'
  | 'left_out';

/**
 * Where a reference sits: a code step's knob (by the step's id), a mention in
 * an Ask AI step (by the step's index), an event filter's items, a once
 * trigger's time, or the schedules' time zone.
 */
export type TemplateReferenceAt =
  | { part: 'knob'; step: string; knob: string }
  | { part: 'mention'; step: number; id: string }
  | { part: 'trigger_scope'; filter: number }
  | { part: 'once'; trigger: number }
  | { part: 'time_zone' };

export type TemplateReference = {
  at: TemplateReferenceAt;
  /** What it names: a knob's item kind, `user`, `channel`, `time`… */
  kind: string;
  /** The knob's or field's own label, or a mention's name. */
  label: string;
  state: TemplateReferenceState;
};

/**
 * A template opened by one person: the routine as it would be created for
 * them, and each place it differs from the author's or holds the author's.
 * The shape of the planned `GET /scheduled-actions/{id}/template/draft`;
 * until it exists, `templateDraftFor` derives it in the browser.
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
 * knobs name the viewer, schedules run in their time zone, items they can't
 * open are emptied for them to pick (knobs, watched items) or left as plain
 * names (mentions), and everything else stays as the author's suggestion.
 * `access` says whether they can open each item by id; an item missing from
 * it stays, and Create's own checks refuse it if it can't be used.
 */
export function templateDraftFor(args: {
  template: RoutineTemplate;
  viewer: TemplateViewer;
  access: ReadonlyMap<string, boolean>;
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
        add({ at, kind: kindName, label: mention.label, state: 'left_out' });
        return mention.label;
      }
      add({ at, kind: kindName, label: mention.label, state: 'suggested' });
      return tag;
    });

  const fillKnob = (stepId: string, knob: Knob): Knob => {
    if (knob.type !== 'entity') return knob;
    const at = { part: 'knob' as const, step: stepId, knob: knob.name };
    const kind = knob.value?.type ?? knob.entity_types[0] ?? 'item';
    const reference = (state: TemplateReferenceState) =>
      add({ at, kind, label: knob.label, state });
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
      .with({ type: 'agent' }, (agent) => ({
        ...agent,
        instructions: fillText(index)(agent.instructions),
      }))
      .with({ type: 'code' }, (code) => {
        const stepId = code.id ?? String(index);
        return {
          ...code,
          knobs: code.knobs?.map((knob) =>
            fillKnob(stepId, knobFromWire(knob))
          ),
        };
      })
      .exhaustive();

  const task: RoutineTask =
    'steps' in template.task
      ? { ...template.task, steps: template.task.steps.map(fillStep) }
      : {
          ...template.task,
          prompt: fillText(0)(template.task.prompt),
          user_prompt: fillText(0)(template.task.user_prompt),
        };

  let filters = 0;
  let triggers = 0;
  const fillTrigger = (trigger: RoutineTrigger): RoutineTrigger =>
    match(trigger)
      .returnType<RoutineTrigger>()
      .with({ type: 'cron' }, (cron) => {
        triggers += 1;
        add({
          at: { part: 'time_zone' },
          kind: 'time_zone',
          label: viewer.timezone,
          state: 'yours',
        });
        return { ...cron, timezone: viewer.timezone };
      })
      .with({ type: 'once' }, (once) => {
        const index = triggers++;
        if (new Date(once.at).getTime() <= args.now.getTime())
          add({
            at: { part: 'once', trigger: index },
            kind: 'time',
            label: 'When it runs',
            state: 'needs_pick',
          });
        return once;
      })
      .with({ type: 'events' }, (events) => {
        triggers += 1;
        return {
          ...events,
          filters: events.filters.map((filter) => {
            const index = filters++;
            if (!filter.ids?.length) return filter;
            const ids = filter.ids.filter((id) => access.get(id) !== false);
            const at = { part: 'trigger_scope' as const, filter: index };
            const kind = filter.events[0]?.split('.')[0] ?? 'item';
            add({
              at,
              kind,
              label: watchedLabel(kind),
              state: ids.length ? 'suggested' : 'needs_pick',
            });
            return { ...filter, ids };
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

/** What an event filter's items are called, by its events' kind. */
function watchedLabel(kind: string) {
  return match(kind)
    .with('channel', () => 'Channels it watches')
    .with('document', () => 'Documents it watches')
    .with('task', () => 'Tasks it watches')
    .with('email', () => 'Email threads it watches')
    .with('call', () => 'Calls it watches')
    .otherwise(() => 'Items it watches');
}

/** A reference's key among a draft's suggestions still to review. */
export function suggestionKey(at: TemplateReferenceAt): string {
  return match(at)
    .with({ part: 'knob' }, (knob) => `knob:${knob.step}:${knob.knob}`)
    .with({ part: 'mention' }, (mention) => `mention:${mention.id}`)
    .with({ part: 'trigger_scope' }, (scope) => `scope:${scope.filter}`)
    .with({ part: 'once' }, (once) => `once:${once.trigger}`)
    .with({ part: 'time_zone' }, () => 'time_zone')
    .exhaustive();
}

/**
 * What a template draft starts with marked as the author's suggestion: every
 * knob of every code step except those that now name the viewer or must be
 * picked (decision D3: plain values can be personal and nothing tells which),
 * and every mention and watched item kept as the author had it.
 */
export function initialSuggestions(draft: TemplateDraft): string[] {
  const settled = new Set(
    draft.references
      .filter((reference) => reference.state !== 'suggested')
      .map((reference) => suggestionKey(reference.at))
  );
  const task = draft.routine.task;
  const knobs =
    'steps' in task
      ? task.steps.flatMap((step, index) =>
          step.type === 'code'
            ? (step.knobs ?? []).map((knob) =>
                suggestionKey({
                  part: 'knob',
                  step: step.id ?? String(index),
                  knob: knob.name,
                })
              )
            : []
        )
      : [];
  const others = draft.references
    .filter(
      (reference) =>
        reference.state === 'suggested' && reference.at.part !== 'knob'
    )
    .map((reference) => suggestionKey(reference.at));
  return [...new Set([...knobs, ...others])].filter((key) => !settled.has(key));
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

/** Whether something the person had to pick has been picked. */
function picked(draft: ScheduleDraft, at: TemplateReferenceAt, now: Date) {
  return match(at)
    .with({ part: 'knob' }, (knob) => {
      const current = knobAt(draft, knob);
      // A knob whose step was removed needs nothing any more.
      return !current || !knobIsEmpty(current);
    })
    .with({ part: 'trigger_scope' }, (scope) => {
      const trigger = eventTriggers(draft)[scope.filter];
      return trigger?.kind !== 'event' || (trigger.ids?.length ?? 1) > 0;
    })
    .with({ part: 'once' }, () =>
      (draft.triggers ?? []).every(
        (trigger) =>
          trigger.kind !== 'schedule' ||
          trigger.frequency !== 'once' ||
          new Date(trigger.onceAt).getTime() > now.getTime()
      )
    )
    .with({ part: 'mention' }, { part: 'time_zone' }, () => true)
    .exhaustive();
}

/** One of the author's values still marked as their suggestion. */
export type TemplateSuggestion =
  | { key: string; kind: 'knob'; step: string; knob: Knob }
  | { key: string; kind: 'reference'; reference: TemplateReference };

/**
 * Where a template draft stands: what the person must still pick before it
 * can be created, the author's values still unreviewed, and what was filled
 * in or left out for them, each said once.
 */
export function templateReview(draft: ScheduleDraft, now: Date) {
  const template = draft.template;
  if (!template) return undefined;
  const picks = template.references
    .filter((reference) => reference.state === 'needs_pick')
    .map((reference) => ({
      reference,
      done: picked(draft, reference.at, now),
    }));
  const texts = routineTexts(draft).join('\n');
  const suggestions = template.suggested.flatMap(
    (key): TemplateSuggestion[] => {
      const reference = template.references.find(
        (item) => suggestionKey(item.at) === key
      );
      if (reference?.at.part === 'mention')
        return texts.includes(reference.at.id)
          ? [{ key, kind: 'reference', reference }]
          : [];
      if (reference && reference.at.part !== 'knob')
        return [{ key, kind: 'reference', reference }];
      const [, step, name] = key.split(':');
      const knob =
        step && name ? knobAt(draft, { step, knob: name }) : undefined;
      return step && knob ? [{ key, kind: 'knob', step, knob }] : [];
    }
  );
  return {
    picks,
    remaining: picks.filter((pick) => !pick.done).length,
    suggestions,
    notes: template.references.filter(
      (reference) =>
        reference.state === 'yours' || reference.state === 'left_out'
    ),
  };
}

/** The draft with `keys` no longer marked as the author's suggestions. */
export function withSuggestionsReviewed(
  draft: ScheduleDraft,
  keys: readonly string[]
): ScheduleDraft {
  const template = draft.template;
  if (!template || !keys.some((key) => template.suggested.includes(key)))
    return draft;
  return {
    ...draft,
    template: {
      ...template,
      suggested: template.suggested.filter((key) => !keys.includes(key)),
    },
  };
}

/**
 * Edited steps into a template draft: a knob whose value the person changed
 * is theirs now, no longer the author's suggestion.
 */
export function withTemplateSteps(
  withSteps: (draft: ScheduleDraft, steps: StepDraft[]) => ScheduleDraft
) {
  return (draft: ScheduleDraft, steps: StepDraft[]): ScheduleDraft => {
    const next = withSteps(draft, steps);
    if (!draft.template) return next;
    // Knob values are plain JSON (a number, text, or an item's type and id).
    const before = new Map(
      codeSteps(draftSteps(draft)).flatMap((step) =>
        step.knobs.map((knob) => [
          `knob:${step.output}:${knob.name}`,
          JSON.stringify(knob.value),
        ])
      )
    );
    const changed = codeSteps(steps).flatMap((step) =>
      step.knobs
        .filter((knob) => {
          const previous = before.get(`knob:${step.output}:${knob.name}`);
          return (
            previous !== undefined && previous !== JSON.stringify(knob.value)
          );
        })
        .map((knob) => `knob:${step.output}:${knob.name}`)
    );
    return withSuggestionsReviewed(next, changed);
  };
}

/** The block a knob's kind of item opens in, for reading whether it opens. */
function knobBlockName(type: KnobEntityType): string | undefined {
  return (
    match(type)
      .returnType<string | undefined>()
      .with(
        'channel',
        'project',
        'database',
        'chat',
        'initiative',
        (block) => block
      )
      .with('document', 'task', () => 'md')
      .with('email_thread', () => 'email')
      .with('crm_company', () => 'company')
      .with('crm_contact', () => 'contact')
      // People aren't opened: the author is filled as the viewer, others stay.
      .with('user', () => undefined)
      .exhaustive()
  );
}

/** The block an event filter's items open in, by its events' kind. */
function eventBlockName(event: string | undefined): string | undefined {
  return match(event?.split('.')[0])
    .returnType<string | undefined>()
    .with('channel', 'email', 'call', (block) => block)
    .with('document', 'task', () => 'md')
    .otherwise(() => undefined);
}

/**
 * Every item of the author's a template names, to learn which the viewer
 * can open before `templateDraftFor` decides what stays: mentions, knob
 * picks and the items event triggers watch.
 */
export function templateItems(
  template: RoutineTemplate
): { id: string; blockName: string }[] {
  const items = new Map<string, string>();
  for (const variable of template.variables)
    if (variable.kind === 'item') items.set(variable.id, variable.block_name);
  if ('steps' in template.task)
    for (const step of template.task.steps)
      for (const knob of step.type === 'code' ? (step.knobs ?? []) : []) {
        if (knob.type !== 'entity' || !knob.value) continue;
        const block = knobBlockName(knob.value.type);
        if (block) items.set(knob.value.id, block);
      }
  const visit = (trigger: ActionTrigger | RoutineTrigger) => {
    if (trigger.type === 'multiple')
      for (const item of trigger.triggers) visit(item);
    if (trigger.type !== 'events') return;
    for (const filter of trigger.filters) {
      const block = eventBlockName(filter.events[0]);
      if (block) for (const id of filter.ids ?? []) items.set(id, block);
    }
  };
  visit(template.trigger);
  return [...items].map(([id, blockName]) => ({ id, blockName }));
}
