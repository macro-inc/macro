/**
 * The status line, decided: the facts a model writes it from, the checks
 * its line must pass, the structured line used when it fails them, the
 * idle line, and when to ask a model at all. Pure: the publisher brings
 * the facts and does the IO.
 */
import type { Status as ScheduleStatus } from '@macro-inc/muppet/utilities/schedules';
import { fill } from '../../prompt/fill.ts';
import { conversationsSource } from '../chat/entry.ts';
import { internalWordingIn } from '../chat/outgoing.ts';
import type { Digest } from '../jobs/digest.ts';
import { redact } from '../tools/secrets.ts';
import factsText from './facts.md' with { type: 'text' };
import type { View, WakeView } from './signals.ts';
import systemText from './system.md' with { type: 'text' };

/** The line's limits, which the harness holds it to as well (80 characters). */
export const maxWords = 8;
export const maxCharacters = 80;
/** No model line sooner than this after the last one. */
export const composeGapMs = 5_000;
/** How often the line is refreshed while a wake runs, and who watches is asked again. */
export const refreshMs = 15_000;
/** How often the idle line is looked at again: what is next moves on with the clock. */
export const idleRefreshMs = 60_000;

/** The model and its limits: one short line, no thinking. */
export const statusModel = 'claude-haiku-4-5-20251001';
export const maxTokens = 40;
/** Claude Haiku 4.5's price per million tokens, in USD. */
const inputUsdPerMillion = 1;
const outputUsdPerMillion = 5;

export const costUsd = (usage: {
  readonly inputTokens: number;
  readonly outputTokens: number;
}): number =>
  (usage.inputTokens * inputUsdPerMillion +
    usage.outputTokens * outputUsdPerMillion) /
  1_000_000;

/** The model's system prompt. */
export const statusSystem = fill(systemText);

/**
 * Credential values shorter than this aren't looked for in a line: a
 * value like `1` or `true` would turn every line down. Real secrets are
 * longer; the shortest the agent stores itself is 16 characters.
 */
const shortestSecret = 6;

/** The values a line is checked against. */
export const secretsToCheck = (values: readonly string[]): readonly string[] =>
  values.filter((value) => value.length >= shortestSecret);

/** One line, whitespace collapsed. */
const oneLine = (text: string): string => text.replace(/\s+/g, ' ').trim();

/** `text` cut to the line's limits: whole words, at most 8 of them and 80 characters. */
export const clampLine = (text: string): string => {
  const words = oneLine(text).split(' ').slice(0, maxWords).join(' ');
  if (words.length <= maxCharacters) return words;
  const cut = words.slice(0, maxCharacters);
  const space = cut.lastIndexOf(' ');
  return space > 0 ? cut.slice(0, space) : cut;
};

/** What a line must never carry, beside secrets and the agent's internals. */
const webAddress =
  /\bhttps?:\/\/|\bwww\.|\b[\w.-]+\.(?:com|org|net|io|dev|app)\/\S/i;
const emailAddress = /\b[\w.+-]+@[\w-]+\.[\w.-]+\b/;
/** A raw id: a UUID, a long hex string, or a long run of digits. */
const rawId =
  /\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-|\b[0-9a-f]{16,}\b|\d{6,}/i;
/** A code-like name: `snake_case`, or `camelCase` (which no everyday word is). */
const codeName = /\b[a-z]+_[a-z_]+\b|\b[a-z]+[A-Z]\w*\b/;
/** Whether `text` has a control character, which no line may. */
const hasControl = (text: string): boolean =>
  [...text].some((character) => {
    const code = character.charCodeAt(0);
    return code < 0x20 || code === 0x7f;
  });

/** Why a line was turned down: a category, never the line. */
export type Rejection =
  | 'empty'
  | 'multiline'
  | 'too_long'
  | 'secret'
  | 'address'
  | 'id'
  | 'internal';

export type Checked =
  | { readonly kind: 'ok'; readonly line: string }
  | { readonly kind: 'rejected'; readonly reason: Rejection };

/**
 * A model's line, checked: one line, within the limits, with no secret,
 * no address and none of the agent's internals (its tools' names, code).
 * Quotes around it and a final full stop are dropped; nothing else is
 * changed, since a line cut short may say something else.
 */
export const checkLine = (
  raw: string,
  {
    secrets,
    toolNames,
  }: {
    readonly secrets: readonly string[];
    readonly toolNames: Iterable<string>;
  }
): Checked => {
  const trimmed = raw.trim();
  if (trimmed.includes('\n')) return { kind: 'rejected', reason: 'multiline' };
  const line = oneLine(trimmed)
    .replace(/^["'“‘`]+|["'”’`]+$/g, '')
    .replace(/(?<!\.)\.$/, '')
    .trim();
  if (line === '') return { kind: 'rejected', reason: 'empty' };
  if (hasControl(line)) return { kind: 'rejected', reason: 'multiline' };
  if (redact(line, secretsToCheck(secrets)) !== line)
    return { kind: 'rejected', reason: 'secret' };
  if (webAddress.test(line) || emailAddress.test(line))
    return { kind: 'rejected', reason: 'address' };
  if (rawId.test(line)) return { kind: 'rejected', reason: 'id' };
  if (internalWordingIn(line, toolNames).length > 0 || codeName.test(line))
    return { kind: 'rejected', reason: 'internal' };
  if (line.split(' ').length > maxWords || line.length > maxCharacters)
    return { kind: 'rejected', reason: 'too_long' };
  return { kind: 'ok', line };
};

/** What stands in for a subject (a goal, a job's label) that can't be shown. */
const unnamed = 'a task';

/** A subject for the structured line: redacted, and plain, or `a task`. */
const subject = (
  text: string,
  guard: {
    readonly secrets: readonly string[];
    readonly toolNames: Iterable<string>;
  }
): string => {
  const clean = oneLine(redact(text, secretsToCheck(guard.secrets)));
  if (
    clean === '' ||
    hasControl(clean) ||
    rawId.test(clean) ||
    clean !== oneLine(text) ||
    internalWordingIn(clean, guard.toolNames).length > 0 ||
    webAddress.test(clean) ||
    emailAddress.test(clean)
  )
    return unnamed;
  // A label starts lower case after "Working on".
  return clean.charAt(0).toLowerCase() + clean.slice(1);
};

/**
 * The line without a model, from the signals alone: the most telling one
 * of any running wake. Always within the limits.
 */
export const structuredLine = (
  view: Pick<View, 'wakes' | 'job'>,
  guard: {
    readonly secrets: readonly string[];
    readonly toolNames: Iterable<string>;
  }
): string => {
  const newestFirst = [...view.wakes].reverse();
  const latestWith = <Key extends keyof WakeView>(key: Key) =>
    newestFirst.find((wake) => wake[key] !== undefined);
  if (latestWith('captcha') !== undefined) return 'Solving a CAPTCHA';
  const goal = latestWith('subgoal')?.subgoal;
  if (goal !== undefined)
    return clampLine(`Working on ${subject(goal, guard)}`);
  if (view.job !== undefined)
    return clampLine(`Working on ${subject(view.job, guard)}`);
  if (latestWith('desktop') !== undefined) return 'Using the desktop';
  if (newestFirst.some(({ event }) => event === conversationsSource))
    return 'Replying to a message';
  return 'Working';
};

/** How much of a request or a message the model is shown. */
const requestCharacters = 500;
const messageCharacters = 200;

const cut = (text: string, characters: number): string => {
  const line = oneLine(text);
  return line.length <= characters ? line : `${line.slice(0, characters)}…`;
};

/** `solveCaptcha` as `solve captcha`, `left_click` as `left click`: what it does, not its name. */
export const plainName = (name: string): string =>
  name
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/[_-]+/g, ' ')
    .toLowerCase()
    .trim();

/** The facts the model writes the line from, every text redacted. */
export const statusFacts = (
  view: Pick<View, 'wakes' | 'job'>,
  secrets: readonly string[]
): string => {
  const hidden = secretsToCheck(secrets);
  const clean = (text: string, characters: number): string =>
    cut(redact(text, hidden), characters);
  const lines = [
    ...(view.job === undefined ? [] : [`- Task: ${clean(view.job, 200)}`]),
    ...view.wakes.flatMap((wake) => [
      `- Woken by: ${plainName(wake.event)}`,
      ...(wake.messages.length > 0
        ? wake.messages.map(
            (message) => `  - A message: ${clean(message, messageCharacters)}`
          )
        : [`  - Asked: ${clean(wake.request, requestCharacters)}`]),
      ...(wake.capabilities.length === 0
        ? []
        : [`  - Using: ${wake.capabilities.map(plainName).join(', ')}`]),
      ...(wake.desktop === undefined
        ? []
        : [`  - On the desktop: ${plainName(wake.desktop)}`]),
      ...(wake.captcha === undefined
        ? []
        : [
            `  - Solving a CAPTCHA${wake.captcha.host === undefined ? '' : ` on ${clean(wake.captcha.host, 100)}`}`,
          ]),
      ...(wake.subgoal === undefined
        ? []
        : [`  - Goal in the browser: ${clean(wake.subgoal, 200)}`]),
    ]),
  ];
  return fill(factsText, { facts: lines.join('\n') });
};

/** Something coming up: a queued job or one of the owner's schedules. */
export type Upcoming = {
  readonly label: string;
  readonly at: Temporal.Instant;
};

/** The queued jobs and the owner's schedules, with when each is next. */
export const upcoming = ({
  schedules,
  digests,
  internal,
}: {
  readonly schedules: readonly ScheduleStatus[];
  readonly digests: readonly Digest[];
  /** Whether a schedule is the agent's own machinery (the heartbeat, the job scan). */
  readonly internal: (name: string) => boolean;
}): readonly Upcoming[] => [
  ...schedules.flatMap(({ name, next, paused }) =>
    paused || next === null || internal(name)
      ? []
      : [{ label: plainName(name), at: Temporal.Instant.from(next) }]
  ),
  ...digests.flatMap((digest) =>
    digest.status === 'queued'
      ? [
          {
            label: digest.label,
            at: Temporal.Instant.from(digest.notBefore ?? digest.queuedAt),
          },
        ]
      : []
  ),
];

const weekdays = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
const months = [
  'Jan',
  'Feb',
  'Mar',
  'Apr',
  'May',
  'Jun',
  'Jul',
  'Aug',
  'Sep',
  'Oct',
  'Nov',
  'Dec',
];
const twoDigits = (value: number): string => value.toString().padStart(2, '0');

/** When, on the owner's clock: `soon`, `at 14:30`, `tomorrow 09:00`, `Tue 09:00` or `Dec 9`. */
export const whenText = (
  at: Temporal.Instant,
  now: Temporal.Instant,
  timeZone: string
): string => {
  if (Temporal.Instant.compare(at, now) <= 0) return 'soon';
  const then = at.toZonedDateTimeISO(timeZone);
  const today = now.toZonedDateTimeISO(timeZone).toPlainDate();
  const time = `${twoDigits(then.hour)}:${twoDigits(then.minute)}`;
  const days = today.until(then.toPlainDate(), { largestUnit: 'days' }).days;
  if (days === 0) return `at ${time}`;
  if (days === 1) return `tomorrow ${time}`;
  if (days < 7) return `${weekdays[then.dayOfWeek - 1] ?? ''} ${time}`;
  return `${months[then.month - 1] ?? ''} ${then.day}`;
};

/** How many words of a label the idle line keeps, so its time always fits. */
const labelWords = 4;

/** The line with no wake running: what is next, or `Idle`. */
export const idleLine = (
  coming: readonly Upcoming[],
  now: Temporal.Instant,
  timeZone: string,
  guard: {
    readonly secrets: readonly string[];
    readonly toolNames: Iterable<string>;
  }
): string => {
  const [next] = [...coming].sort((a, b) =>
    Temporal.Instant.compare(a.at, b.at)
  );
  if (next === undefined) return 'Idle';
  const label = subject(next.label, guard)
    .split(' ')
    .slice(0, labelWords)
    .join(' ');
  return clampLine(`Next: ${label}, ${whenText(next.at, now, timeZone)}`);
};

/** What a round does once it knows who watches. */
export type Decision =
  /** Ask the model for a new line. */
  | 'compose'
  /** Nobody watches: the structured line will do. */
  | 'unwatched'
  /** Changed, but the last model line was too recent: try again when the gap is over. */
  | 'debounced'
  /** Watched, and the line already says what is going on. */
  | 'unchanged';

export const decide = ({
  changed,
  watched,
  sinceComposedMs,
}: {
  /** The signals changed since the last model line. */
  readonly changed: boolean;
  readonly watched: boolean;
  /** Since the last model call; undefined if there was none. */
  readonly sinceComposedMs: number | undefined;
}): Decision => {
  if (!watched) return 'unwatched';
  if (!changed) return 'unchanged';
  if (sinceComposedMs !== undefined && sinceComposedMs < composeGapMs)
    return 'debounced';
  return 'compose';
};
