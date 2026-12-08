import type {
  RoutineTemplate,
  ShareRoutineTemplate,
  TemplateVariable,
} from '@service-scheduled-action/generated/schemas';
import { match } from 'ts-pattern';
import type { ScheduleDraft } from './draft';
import type { StepDraft } from './routine-steps';

export const MENTION_PATTERN =
  /<m-(user|document)-mention>([\s\S]*?)<\/m-\1-mention>/g;

export type Mention =
  | { kind: 'user'; id: string; label: string; email?: string }
  | { kind: 'item'; id: string; label: string; blockName: string };

export function parseMention(kind: string, json: string): Mention | undefined {
  try {
    const data: unknown = JSON.parse(json);
    if (!data || typeof data !== 'object') return undefined;
    const field = (name: string) => {
      const value = (data as Record<string, unknown>)[name];
      return typeof value === 'string' ? value : undefined;
    };
    if (kind === 'user') {
      const id = field('userId');
      if (!id) return undefined;
      const email = field('email');
      return {
        kind: 'user',
        id,
        email,
        label: field('displayName') || email?.split('@')[0] || id,
      };
    }
    const id = field('documentId');
    if (!id) return undefined;
    return {
      kind: 'item',
      id,
      label: field('documentName') || 'Untitled',
      blockName: field('blockName') ?? 'md',
    };
  } catch {
    return undefined;
  }
}

/**
 * The block name of a placeholder mention: where a template mentioned an item
 * the person can't open, they must mention one of theirs or delete it. Its
 * name is the item's kind (`document`, `channel`), never the author's item.
 * The app's mention renderer draws it as a red "Missing …".
 */
export const MISSING_MENTION_BLOCK = 'missing';

/** A placeholder mention, as instructions store it. */
export function missingMention(id: string, kind: string): string {
  const data = JSON.stringify({
    documentId: id,
    documentName: kind,
    blockName: MISSING_MENTION_BLOCK,
  });
  return `<m-document-mention>${data}</m-document-mention>`;
}

/** The ids of the placeholder mentions a text still holds. */
export function missingMentionIds(text: string): string[] {
  return [...text.matchAll(MENTION_PATTERN)].flatMap(([, kind, json]) => {
    const mention = kind && json ? parseMention(kind, json) : undefined;
    return mention?.kind === 'item' &&
      mention.blockName === MISSING_MENTION_BLOCK
      ? [mention.id]
      : [];
  });
}

/** Whether a text still holds a placeholder for an item to pick. */
export function hasMissingMention(text: string): boolean {
  return missingMentionIds(text).length > 0;
}

/** Text with each mention written as its name, for a one-line preview. */
export function mentionsAsText(text: string): string {
  return text.replace(MENTION_PATTERN, (tag, kind: string, json: string) => {
    const mention = parseMention(kind, json);
    if (!mention) return tag;
    if (mention.kind === 'user') return `@${mention.label}`;
    return mention.blockName === MISSING_MENTION_BLOCK
      ? `[${mention.label}]`
      : mention.label;
  });
}

/** `macro|<email>` principals and bare emails name the same person. */
export function isSameUser(
  mention: { id: string; email?: string },
  userId: string
) {
  return (
    mention.id === userId ||
    (mention.email !== undefined && `macro|${mention.email}` === userId)
  );
}

/**
 * The steps with every text that can mention people or items passed through
 * `fill`: each Ask AI step's instructions. Sharing reads references from the
 * same texts that activation fills in.
 */
export function mapStepTexts(
  steps: StepDraft[],
  fill: (text: string) => string
): StepDraft[] {
  return steps.map((step) =>
    match(step)
      .returnType<StepDraft>()
      .with({ kind: 'agent' }, (agent) => ({
        ...agent,
        instructions: fill(agent.instructions),
      }))
      // Code reads its inputs from the trigger; a template can't fill it in.
      .with({ kind: 'code' }, (step) => step)
      .exhaustive()
  );
}

/** Every text in a routine that can mention people or items. */
export function routineTexts(draft: ScheduleDraft): string[] {
  if (!draft.steps) return [draft.basePrompt ?? '', draft.prompt];
  const texts: string[] = [];
  mapStepTexts(draft.steps, (text) => {
    texts.push(text);
    return text;
  });
  return texts;
}

/** The ID a variable is keyed by within one template. */
export function variableKey(variable: TemplateVariable): string {
  return match(variable)
    .with({ kind: 'user' }, { kind: 'item' }, (reference) => reference.id)
    .with({ kind: 'time_zone' }, () => 'time_zone')
    .exhaustive();
}

/**
 * The user-specific parts of a routine, as the defaults its owner starts from
 * when sharing it: the owner's own mentions and the schedule's time zone fill
 * in as whoever activates it, and every other reference stays the same.
 */
export function extractTemplateVariables(args: {
  /** Every text that can mention people or items (`routineTexts`). */
  texts: readonly string[];
  /** The time zone its schedules run in; absent for event-only routines. */
  timezone: string | undefined;
  authorId: string;
}): TemplateVariable[] {
  const variables = new Map<string, TemplateVariable>();
  const mentions = args.texts.flatMap((text) => [
    ...text.matchAll(MENTION_PATTERN),
  ]);
  for (const [, kind, json] of mentions) {
    const mention = parseMention(kind, json);
    if (!mention || variables.has(mention.id)) continue;
    variables.set(
      mention.id,
      mention.kind === 'user'
        ? {
            kind: 'user',
            id: mention.id,
            label: mention.label,
            fill: isSameUser(mention, args.authorId) ? 'activator' : 'shared',
          }
        : {
            kind: 'item',
            id: mention.id,
            block_name: mention.blockName,
            label: mention.label,
            fill: 'shared',
          }
    );
  }
  if (args.timezone) {
    variables.set('time_zone', {
      kind: 'time_zone',
      timezone: args.timezone,
      fill: 'activator',
    });
  }
  return [...variables.values()];
}

/** The time zone a routine's schedules run in; absent for event-only routines. */
function routineTimezone(draft: ScheduleDraft | undefined) {
  const schedule = draft?.triggers?.find(
    (trigger) => trigger.kind === 'schedule'
  );
  if (schedule?.kind === 'schedule') return schedule.timezone;
  return draft?.triggers ? undefined : draft?.timezone;
}

/**
 * What sharing a routine publishes: its current references, each filled the
 * way the template already shared fills it, else by the defaults.
 */
export function templateShareBody(args: {
  draft: ScheduleDraft | undefined;
  authorId: string;
  shared: RoutineTemplate | null;
}): ShareRoutineTemplate {
  const previous = new Map(
    (args.shared?.variables ?? []).map((variable) => [
      variableKey(variable),
      variable.fill,
    ])
  );
  return {
    description: args.shared?.description ?? '',
    variables: extractTemplateVariables({
      texts: args.draft ? routineTexts(args.draft) : [],
      timezone: routineTimezone(args.draft),
      authorId: args.authorId,
    }).map((variable) => ({
      ...variable,
      fill: previous.get(variableKey(variable)) ?? variable.fill,
    })),
  };
}
