import { markdownToSearchText } from '@macro-inc/lexical-core/utils/parsers';
import { z } from 'zod';
import { searchFiltersSchema } from '../../next-soup/core/search-filters';
import { formatRecipientTerms } from './recipients';
import { recurrenceConfigSchema } from './recurrence';

export const intentSchema = z.enum([
  'ai',
  'search',
  'email',
  'note',
  'task',
  'calendar',
  'message',
]);
export type Intent = z.infer<typeof intentSchema>;
export const intents = intentSchema.options;
export const intentLabels: Record<Intent, string> = {
  ai: 'AI',
  search: 'Search',
  email: 'Email',
  note: 'Note',
  task: 'Task',
  calendar: 'Event',
  message: 'Message',
};
export const actionLabels: Record<Intent, string> = {
  ai: 'Ask AI',
  search: 'Search Macro',
  email: 'Send email',
  note: 'Create note',
  task: 'Create task',
  calendar: 'Create event',
  message: 'Send message',
};
export const fieldsSchema = z.object({
  title: z.string().default(''),
  body: z.string().default(''),
  subject: z.string().default(''),
  recipients: z.string().default(''),
  cc: z.string().default(''),
  bcc: z.string().default(''),
  query: z.string().default(''),
  searchFilters: z.string().default(''),
  /** What the tokens of an edited Search for stand for, by id. */
  searchBindings: z.string().default(''),
  /** The operators of an edited Search for that still hold its search. */
  searchHeld: z.string().default(''),
  start: z.string().default(''),
  start_assumption: z.string().default(''),
  end: z.string().default(''),
  due_date: z.string().default(''),
  location: z.string().default(''),
  guests: z.string().default(''),
  recurrence: z.string().default(''),
  calendarId: z.string().default(''),
  inboxId: z.string().default(''),
  taskProperties: z.string().default(''),
  noteTags: z.string().default(''),
  properties: z.string().default(''),
  botId: z.string().default(''),
  model: z.string().default(''),
});
export type InputFields = z.infer<typeof fieldsSchema>;
export type Field = keyof InputFields;
export type Scores = { intent: Intent; score: number }[];
export const scoresSchema = z.array(
  z.object({ intent: intentSchema, score: z.number().min(0).max(1) })
);
export const suggestionsSchema = z.object({
  title: z.string().nullish(),
  body: z.string().nullish(),
  subject: z.string().nullish(),
  recipients: z.array(z.string()).default([]),
  cc: z.array(z.string()).optional(),
  bcc: z.array(z.string()).optional(),
  query: z.string().nullish(),
  searchFilters: searchFiltersSchema.nullish(),
  start: z.string().nullish(),
  start_assumption: z.string().nullish(),
  end: z.string().nullish(),
  due_date: z.string().nullish(),
  location: z.string().nullish(),
  guests: z.array(z.string()).default([]),
  recurrence: recurrenceConfigSchema.nullish(),
  properties: z
    .array(z.object({ name: z.string(), values: z.array(z.string()) }))
    .optional(),
});
export type Suggestions = z.infer<typeof suggestionsSchema>;

export function rankIntents(scores: Scores): Scores {
  return [...scores].sort((a, b) => b.score - a.score);
}

export function inferIntent(scores: Scores): Intent | undefined {
  return rankIntents(scores)[0]?.intent;
}

export const draftSchema = z.object({
  submissionId: z.string().uuid().optional(),
  text: z.string(),
  intent: intentSchema.optional(),
  locked: z.boolean(),
  fields: z.record(intentSchema, fieldsSchema.partial()).default({
    ai: {},
    search: {},
    email: {},
    note: {},
    task: {},
    calendar: {},
    message: {},
  }),
  edited: z
    .record(intentSchema, z.array(z.enum(fieldsSchema.keyof().options)))
    .default({
      ai: [],
      search: [],
      email: [],
      note: [],
      task: [],
      calendar: [],
      message: [],
    }),
});
export type Draft = z.infer<typeof draftSchema>;
export function emptyDraft(): Draft {
  return draftSchema.parse({ text: '', locked: false });
}

/**
 * Whether the first edit of a draft given back with its text selected types
 * over that text, so the draft starts over instead of keeping its type and
 * fields. An insertion or deletion anywhere keeps the rest of the text around
 * it, and its type and fields, as in a draft never closed. Typing over leaves
 * at most one character in place by chance, such as a first letter that
 * matches the text's.
 */
export function typesOverKeptText(kept: string, text: string) {
  const longest = Math.min(kept.length, text.length);
  let start = 0;
  while (start < longest && kept[start] === text[start]) start++;
  let end = 0;
  while (
    end < longest - start &&
    kept[kept.length - 1 - end] === text[text.length - 1 - end]
  )
    end++;
  return start + end <= 1;
}

export function applySuggestions(
  fields: Partial<InputFields>,
  edited: Field[],
  suggestions: Partial<Suggestions>
): Partial<InputFields> {
  const next = { ...fields };
  for (const key of Object.keys(suggestions) as (keyof Suggestions)[]) {
    if (edited.includes(key)) continue;
    const suggested = suggestions[key];
    const value =
      key === 'body'
        ? suggested
        : plainText(
            // Search for holds words, so a link or mention the editor wrote
            // as markup (a typed address is an `<m-link>`) is its text, in
            // the source shown while extraction runs and in what the model
            // copies from it.
            key === 'query' && typeof suggested === 'string'
              ? markdownToSearchText(suggested)
              : suggested
          );
    if (key === 'recurrence') next[key] = value ? JSON.stringify(value) : '';
    else if (key === 'properties' || key === 'searchFilters')
      next[key] = JSON.stringify(value ?? []);
    else if (
      key === 'recipients' ||
      key === 'cc' ||
      key === 'bcc' ||
      key === 'guests'
    )
      next[key] = formatRecipientTerms(plainText(suggestions[key] ?? []));
    else next[key] = typeof value === 'string' ? value : '';
  }
  return next;
}

// A code span, closed by a backtick run as long as the one that opened it, or
// a Markdown escape. Matches run left to right, so an escaped backtick is taken
// by its escape before it can open a span, while an escaped backslash leaves
// the backtick after it free to open one.
const CODE_SPAN_OR_ESCAPE =
  /(?<!`)(`+)[\s\S]*?(?<!`)\1(?!`)|\\([!-/:-@[-`{-~])/g;

/**
 * Command K's editor writes its text as Markdown, which escapes punctuation
 * (`in\_progress`), and the model copies the escapes into what it extracts.
 * Every field but a body is plain text, the names in search filters and
 * recipient lists included, so it shows the text as typed. Markdown never
 * escapes inside a code span, so a backslash there stays.
 */
function plainText<T>(value: T): T {
  if (typeof value === 'string')
    return value.replace(
      CODE_SPAN_OR_ESCAPE,
      (match, run: string | undefined, escaped: string | undefined) =>
        run ? match : (escaped ?? match)
    ) as T;
  if (Array.isArray(value)) return value.map(plainText) as T;
  if (value && typeof value === 'object')
    return Object.fromEntries(
      Object.entries(value).map(([key, item]) => [key, plainText(item)])
    ) as T;
  return value;
}

/** A changed thought invalidates model-owned fields, including inactive types. */
export function updateDraftText(draft: Draft, text: string): Draft {
  const fields = { ...draft.fields };
  for (const intent of intents) {
    const next = { ...fields[intent] };
    for (const key of suggestionsSchema.keyof().options) {
      if (!draft.edited[intent].includes(key)) next[key] = '';
    }
    fields[intent] = next;
  }
  return { ...draft, text, fields };
}

export type Submission = {
  intent: Intent;
  text: string;
  fields: InputFields;
  id: string;
};
export type SubmissionResult = {
  message: string;
  open?: () => void;
  /** What `open` shows takes the keyboard, which can be in another split. */
  takesKeyboard?: boolean;
};

export function missingFields(input: Submission): string | undefined {
  const f = input.fields;
  if (!input.text.trim()) return 'Type something to begin';
  if (['note', 'task', 'calendar'].includes(input.intent) && !f.title.trim())
    return 'Add a title';
  if (['email', 'message'].includes(input.intent)) {
    const addresses =
      input.intent === 'email' ? [f.recipients, f.cc, f.bcc] : [f.recipients];
    if (!addresses.some((value) => value.trim())) return 'Choose a recipient';
    if (!f.body.trim()) return 'Add the outgoing message';
  }
  if (input.intent === 'email' && !f.subject.trim()) return 'Add a subject';
  if (input.intent === 'calendar') {
    const start = new Date(f.start).getTime();
    const end = new Date(f.end).getTime();
    if (
      !f.start ||
      !f.end ||
      !Number.isFinite(start) ||
      !Number.isFinite(end) ||
      end <= start
    )
      return 'Choose a valid start and end time';
  }
}
