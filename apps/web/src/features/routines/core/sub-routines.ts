import type { RoutineSubRoutine } from '@service-scheduled-action/generated/schemas';
import type { StepDraft } from './routine-steps';

/** Where `subRoutines.<id>` (or `subRoutines['<id>']`) names a definition. */
const SPAWN_REFERENCE =
  /\bsubRoutines\s*(?:\??\.\s*([A-Za-z_$][\w$]*)|\[\s*(['"`])([^'"`]+)\2\s*\])/g;

/** Where a sub-routine's step spawns a sibling: `macro.routines.spawn('<id>'`. */
const SPAWN_CALL =
  /\bmacro\s*\.\s*routines\s*\.\s*spawn\s*\(\s*(['"`])([A-Za-z_][\w]*)\1/g;

/**
 * The definitions a code step's source names, each once, in order: through
 * `subRoutines.<id>` or `macro.routines.spawn('<id>', ...)`, never in a
 * comment or inside a string.
 */
export function spawnedIds(source: string): string[] {
  const code = withoutComments(source);
  const bare = withoutStrings(code);
  const found = [
    ...[...code.matchAll(SPAWN_REFERENCE)].map((match) => ({
      at: match.index,
      id: match[1] ?? match[3],
    })),
    ...[...code.matchAll(SPAWN_CALL)].map((match) => ({
      at: match.index,
      id: match[2],
    })),
  ].sort((a, b) => a.at - b.at);
  const ids: string[] = [];
  for (const { at, id } of found) {
    // Blanked here means the name sits inside a string.
    if (bare[at] === ' ') continue;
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
 * The source (comments already blanked) with what is inside each string
 * blanked to spaces, its quotes kept, so offsets stay where they were.
 */
function withoutStrings(source: string): string {
  let out = '';
  let quote: string | undefined;
  for (let at = 0; at < source.length; at++) {
    const char = source[at];
    if (!quote) {
      if (char === '"' || char === "'" || char === '`') quote = char;
      out += char;
      continue;
    }
    if (char === quote) {
      quote = undefined;
      out += char;
      continue;
    }
    out += char === '\n' ? '\n' : ' ';
    if (char === '\\' && at + 1 < source.length) {
      at++;
      out += source[at] === '\n' ? '\n' : ' ';
    }
  }
  return out;
}

/**
 * An object literal (from `{` to `}`) with everything nested inside it (in
 * an inner object, array or call) blanked to spaces, strings at its own
 * level kept, so only its own fields can be read.
 */
function ownFields(literal: string): string {
  let out = '';
  let depth = 0;
  let quote: string | undefined;
  for (let at = 0; at < literal.length; at++) {
    const char = literal[at];
    const own = depth <= 1;
    if (quote) {
      out += own ? char : ' ';
      if (char === '\\' && at + 1 < literal.length) {
        at++;
        out += own ? literal[at] : ' ';
      } else if (char === quote) quote = undefined;
      continue;
    }
    if (char === '"' || char === "'" || char === '`') quote = char;
    else if (char === '{' || char === '[' || char === '(') depth++;
    else if (char === '}' || char === ']' || char === ')') depth--;
    out += own || depth <= 1 ? char : ' ';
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

/**
 * The plain string literal given for `key`, without interpolation. The key
 * is found outside strings, so text inside another field's string (a code
 * step's source) is never read as a field.
 */
function stringField(literal: string, key: string): string | undefined {
  const keyAt = new RegExp(`\\b${key}\\s*:\\s*`).exec(withoutStrings(literal));
  if (!keyAt) return undefined;
  const found =
    /^(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|`((?:[^`\\$]|\\.|\$(?!\{))*)`)/.exec(
      literal.slice(keyAt.index + keyAt[0].length)
    );
  const value = found?.[1] ?? found?.[2] ?? found?.[3];
  return value?.replace(/\\(.)/g, (_, char: string) =>
    char === 'n' ? '\n' : char
  );
}

/**
 * The instructions of the Ask AI step in a create's own `steps: [...]`, read
 * at that step's own level. `own` is `literal` with its nested parts blanked;
 * `steps` is found outside strings, like every field here.
 */
function agentInstructions(literal: string, own: string): string | undefined {
  const stepsAt = /\bsteps\s*:\s*\[/.exec(withoutStrings(own));
  if (!stepsAt) return undefined;
  const start = stepsAt.index + stepsAt[0].length;
  let depth = 0;
  let quote: string | undefined;
  for (let at = start; at < literal.length; at++) {
    const char = literal[at];
    if (quote) {
      if (char === '\\') at++;
      else if (char === quote) quote = undefined;
      continue;
    }
    if (char === '"' || char === "'" || char === '`') quote = char;
    else if (char === '[' || char === '(') depth++;
    else if ((char === ']' || char === ')') && depth-- === 0) return undefined;
    else if (char === '{' && depth === 0) {
      const step = objectLiteral(literal, at);
      if (!step) return undefined;
      const fields = ownFields(step);
      if (stringField(fields, 'type') === 'agent') {
        const found = stringField(fields, 'instructions');
        if (found) return found;
      }
      at += step.length - 1;
    }
  }
  return undefined;
}

/** Routines a code step's source creates inline, in the order it calls them. */
export function inlineSubRoutines(code: string): InlineSubRoutine[] {
  const source = withoutComments(code);
  const found: InlineSubRoutine[] = [];
  for (const call of source.matchAll(CREATE_CALL)) {
    const literal = objectLiteral(source, call.index + call[0].length - 1);
    if (!literal) continue;
    // Only the create's own fields: a step or knob inside it has a `name`
    // of its own.
    const own = ownFields(literal);
    const triggerAt = /\btrigger\s*:\s*\{/.exec(withoutStrings(own));
    const triggerLiteral =
      triggerAt &&
      objectLiteral(literal, triggerAt.index + triggerAt[0].length - 1);
    const trigger =
      triggerLiteral && stringField(ownFields(triggerLiteral), 'type');
    const name = stringField(own, 'name');
    const instructions =
      stringField(own, 'userPrompt') ??
      stringField(own, 'instructions') ??
      stringField(own, 'prompt') ??
      agentInstructions(literal, own);
    found.push({
      ...(name ? { name } : {}),
      ...(trigger ? { trigger } : {}),
      ...(instructions ? { instructions } : {}),
    });
  }
  return found;
}
