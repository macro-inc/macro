/**
 * Side effects as session entries. A capability that changes the world (a
 * chat send, a task) asks before it acts and says when it has: `started`,
 * then `committed` with what it made, both `macro.effect` entries in the
 * session of the run whose tool call ran it. The session's one writer is
 * the teammate's process, so a script's process asks it through the relay.
 *
 * The action's id is stable for one action of one tool call:
 * hash(session, tool call, effect, target, n), the n-th such effect of that
 * call. It is what goes downstream where Macro deduplicates, and a start
 * whose action is already committed (the same call run again) is answered
 * with what it made, never done twice. A run resumed after a crash makes new
 * tool calls; it learns what its cut-off calls did from `resume.ts`, not by
 * having its sends swallowed: the same text sent again on purpose is sent.
 */
import type { SessionEntry } from '@earendil-works/pi-coding-agent';
import { z } from 'zod';
import { Effect, effectEntry } from './resume.ts';

/** What a capability asks before it acts. */
export const EffectStart = z.object({
  wakeId: z.string(),
  invocationId: z.string(),
  effect: z.string(),
  target: z.string().optional(),
  /** How many of this effect on this target the script asked for before: a run of the same call again counts the same. */
  n: z.number().int().nonnegative(),
});
export type EffectStart = z.infer<typeof EffectStart>;

/** What a capability says once it has acted. */
export const EffectCommit = z.object({
  wakeId: z.string(),
  invocationId: z.string(),
  actionId: z.string(),
  effect: z.string(),
  target: z.string().optional(),
  /** What it made, e.g. a message's channel and id. */
  ref: z.string(),
});
export type EffectCommit = z.infer<typeof EffectCommit>;

/** The answer to a start: go ahead, or it was done already (with what it made). */
export const EffectAnswer = z.object({
  actionId: z.string(),
  done: z.boolean(),
  ref: z.string().optional(),
});
export type EffectAnswer = z.infer<typeof EffectAnswer>;

/** The part of a session effects read and write. */
export type EffectSession = {
  readonly getSessionId: () => string;
  readonly getEntries: () => SessionEntry[];
  readonly appendCustomEntry: (customType: string, data?: unknown) => string;
};

const effectsIn = (session: EffectSession): readonly Effect[] =>
  session.getEntries().flatMap((entry) => {
    if (entry.type !== 'custom' || entry.customType !== effectEntry) return [];
    const effect = Effect.safeParse(entry.data);
    return effect.success ? [effect.data] : [];
  });

/** Records a start, or answers that the action was already done. `hash` is a sha256 of text, as hex. */
export const startEffect = (
  session: EffectSession,
  start: EffectStart,
  hash: (text: string) => string
): EffectAnswer => {
  const effects = effectsIn(session);
  // JSON keeps an absent target apart from an empty one.
  const actionId = hash(
    JSON.stringify([
      session.getSessionId(),
      start.invocationId,
      start.effect,
      start.target ?? null,
      start.n,
    ])
  );
  const committed = effects.find(
    (effect) => effect.actionId === actionId && effect.phase === 'committed'
  );
  if (committed !== undefined)
    return {
      actionId,
      done: true,
      ...(committed.ref === undefined ? {} : { ref: committed.ref }),
    };
  const entry: Effect = {
    actionId,
    toolCallId: start.invocationId,
    effect: start.effect,
    ...(start.target === undefined ? {} : { target: start.target }),
    phase: 'started',
  };
  session.appendCustomEntry(effectEntry, entry);
  return { actionId, done: false };
};

/** Records that an action happened, with what it made. */
export const commitEffect = (
  session: EffectSession,
  commit: EffectCommit
): void => {
  const entry: Effect = {
    actionId: commit.actionId,
    toolCallId: commit.invocationId,
    effect: commit.effect,
    ...(commit.target === undefined ? {} : { target: commit.target }),
    phase: 'committed',
    ref: commit.ref,
  };
  session.appendCustomEntry(effectEntry, entry);
};
