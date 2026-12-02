import type { RoutineSubRoutine } from '@service-scheduled-action/generated/schemas';
import type { StepDraft } from './routine-steps';

/** Where `subRoutines.<id>` (or `subRoutines['<id>']`) names a definition. */
const SPAWN_REFERENCE =
  /\bsubRoutines\s*(?:\??\.\s*([A-Za-z_$][\w$]*)|\[\s*(['"`])([^'"`]+)\2\s*\])/g;

/** The definitions a code step's source names, each once, in order. */
export function spawnedIds(source: string): string[] {
  const ids: string[] = [];
  for (const found of withoutComments(source).matchAll(SPAWN_REFERENCE)) {
    const id = found[1] ?? found[3];
    if (id && !ids.includes(id)) ids.push(id);
  }
  return ids;
}

/**
 * Which step each definition shows under: the first code step that names
 * it. `unplaced` holds those no step names, in their stored order.
 */
export function placeSubRoutines(
  steps: StepDraft[],
  definitions: readonly RoutineSubRoutine[]
): { byStep: Map<string, string[]>; unplaced: string[] } {
  const defined = new Set(definitions.map((definition) => definition.id));
  const placed = new Set<string>();
  const byStep = new Map<string, string[]>();
  for (const step of steps) {
    if (step.kind !== 'code') continue;
    const ids = spawnedIds(step.source).filter(
      (id) => defined.has(id) && !placed.has(id)
    );
    for (const id of ids) placed.add(id);
    if (ids.length) byStep.set(step.id, ids);
  }
  const unplaced = definitions
    .map((definition) => definition.id)
    .filter((id) => !placed.has(id));
  return { byStep, unplaced };
}

/** The definitions with the one whose id is `id` replaced by `next`. */
export function withSubRoutine(
  definitions: readonly RoutineSubRoutine[],
  id: string,
  next: RoutineSubRoutine
): RoutineSubRoutine[] {
  return definitions.map((definition) =>
    definition.id === id ? next : definition
  );
}

/** What starts a sub-routine, for its pill. */
export type SubRoutineStart =
  | { kind: 'once'; afterMinutes?: number }
  | { kind: 'cron'; schedule: string; timezone: string };

export function subRoutineStart(
  definition: Pick<RoutineSubRoutine, 'trigger'>
): SubRoutineStart {
  const trigger = definition.trigger;
  if (trigger.type === 'cron')
    return {
      kind: 'cron',
      schedule: trigger.schedule,
      timezone: trigger.timezone,
    };
  return trigger.after_minutes != null
    ? { kind: 'once', afterMinutes: trigger.after_minutes }
    : { kind: 'once' };
}

/**
 * A routine a code step creates with an inline `macro.routines.create({...})`,
 * as routines did before sub-routines were defined on the program. Read from
 * the code, so what it shows is a best effort and can't be edited.
 */
export type InlineSubRoutine = {
  name?: string;
  /** The trigger's `type`, such as `once` or `cron`. */
  trigger?: string;
  /** Its Ask AI instructions, when it gives them as a plain string. */
  instructions?: string;
};

const CREATE_CALL = /\bmacro\s*\.\s*routines\s*\.\s*create\s*\(\s*\{/g;

/**
 * The source with its comments blanked to spaces, strings kept, so a call
 * written in a comment isn't read and offsets stay where they were.
 */
function withoutComments(source: string): string {
  let out = '';
  let quote: string | undefined;
  for (let at = 0; at < source.length; at++) {
    const char = source[at];
    if (quote) {
      out += char;
      if (char === '\\' && at + 1 < source.length) out += source[++at];
      else if (char === quote) quote = undefined;
      continue;
    }
    const next = source[at + 1];
    if (char === '/' && (next === '/' || next === '*')) {
      const close = next === '/' ? '\n' : '*/';
      const found = source.indexOf(close, at + 2);
      const end = found < 0 ? source.length : found + (next === '/' ? 0 : 2);
      out += source.slice(at, end).replace(/[^\n]/g, ' ');
      at = end - 1;
      continue;
    }
    if (char === '"' || char === "'" || char === '`') quote = char;
    out += char;
  }
  return out;
}

/**
 * The object literal that starts at `open` (a `{`), up to its matching `}`,
 * skipping strings; undefined when it never closes. Comments are already
 * blanked.
 */
function objectLiteral(source: string, open: number): string | undefined {
  let depth = 0;
  let quote: string | undefined;
  for (let at = open; at < source.length; at++) {
    const char = source[at];
    if (quote) {
      if (char === '\\') at++;
      else if (char === quote) quote = undefined;
      continue;
    }
    if (char === '"' || char === "'" || char === '`') quote = char;
    else if (char === '{') depth++;
    else if (char === '}') {
      depth--;
      if (depth === 0) return source.slice(open, at + 1);
    }
  }
  return undefined;
}

/** The plain string literal given for `key`, without interpolation. */
function stringField(literal: string, key: string): string | undefined {
  const found = new RegExp(
    `\\b${key}\\s*:\\s*(?:"((?:[^"\\\\]|\\\\.)*)"|'((?:[^'\\\\]|\\\\.)*)'|\`((?:[^\`\\\\$]|\\\\.|\\$(?!\\{))*)\`)`
  ).exec(literal);
  const value = found?.[1] ?? found?.[2] ?? found?.[3];
  return value?.replace(/\\(.)/g, (_, char: string) =>
    char === 'n' ? '\n' : char
  );
}

/** Routines a code step's source creates inline, in the order it calls them. */
export function inlineSubRoutines(code: string): InlineSubRoutine[] {
  const source = withoutComments(code);
  const found: InlineSubRoutine[] = [];
  for (const call of source.matchAll(CREATE_CALL)) {
    const literal = objectLiteral(source, call.index + call[0].length - 1);
    if (!literal) continue;
    const trigger = /\btrigger\s*:\s*\{[^}]*?\btype\s*:\s*['"`](\w+)['"`]/.exec(
      literal
    )?.[1];
    const name = stringField(literal, 'name');
    const instructions =
      stringField(literal, 'userPrompt') ??
      stringField(literal, 'instructions') ??
      stringField(literal, 'prompt');
    found.push({
      ...(name ? { name } : {}),
      ...(trigger ? { trigger } : {}),
      ...(instructions ? { instructions } : {}),
    });
  }
  return found;
}
