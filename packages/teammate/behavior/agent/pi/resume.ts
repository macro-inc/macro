/**
 * What a session that was cut off (the process died mid-tool) says before it
 * goes on. Pi finishes an assistant message before it runs its tools, so a
 * tool call on the branch with no result is one that may or may not have
 * happened. Left alone, Pi tells the model "No result provided" and the model
 * runs it again. Instead each gets a real result, chosen by the effects its
 * capabilities recorded (`macro.effect` entries: `started` before a side
 * effect, `committed` once it happened).
 */
import type { SessionEntry } from '@earendil-works/pi-coding-agent';
import { z } from 'zod';

/** The custom entry a capability writes around a side effect. */
export const effectEntry = 'macro.effect';

export const Effect = z.object({
  /** Stable across a restart: hash(session, tool call, effect, n), sent downstream where Macro deduplicates. */
  actionId: z.string(),
  /** The tool call that ran it. */
  toolCallId: z.string(),
  /** What it does, e.g. `chat.send`. */
  effect: z.string(),
  /** An opaque id of what it acts on, e.g. a channel id. */
  target: z.string().optional(),
  phase: z.enum(['started', 'committed']),
  /** What it made, once committed, e.g. a message id. */
  ref: z.string().optional(),
});
export type Effect = z.infer<typeof Effect>;

export type Dangling = {
  readonly toolCallId: string;
  readonly toolName: string;
  /** What the model is told happened. */
  readonly text: string;
};

const describe = (effects: readonly Effect[]): string => {
  const byAction = new Map<string, Effect[]>();
  for (const effect of effects)
    byAction.set(effect.actionId, [
      ...(byAction.get(effect.actionId) ?? []),
      effect,
    ]);
  if (byAction.size === 0)
    return 'Interrupted by a restart before it had any effect: safe to retry.';
  const actions = [...byAction.values()].map((phases) => {
    const committed = phases.find(({ phase }) => phase === 'committed');
    const [first] = phases;
    const what = `${first?.effect ?? 'an effect'}${first?.target === undefined ? '' : ` to ${first.target}`}`;
    return committed === undefined
      ? {
          done: false,
          text: `may have happened (${what}); check before repeating`,
        }
      : {
          done: true,
          text: `done before the restart: ${what}${committed.ref === undefined ? '' : ` (${committed.ref})`}`,
        };
  });
  const lead = actions.every(({ done }) => done)
    ? 'Interrupted by a restart after it finished its effects'
    : 'Interrupted by a restart';
  return `${lead}: ${actions.map(({ text }) => text).join('; ')}.`;
};

/** The tool calls on `branch` with no result, each with what to tell the model about it. */
export const dangling = (
  branch: readonly SessionEntry[]
): readonly Dangling[] => {
  const answered = new Set<string>();
  const effects: Effect[] = [];
  const calls: { toolCallId: string; toolName: string }[] = [];
  for (const entry of branch) {
    if (entry.type === 'custom' && entry.customType === effectEntry) {
      const effect = Effect.safeParse(entry.data);
      if (effect.success) effects.push(effect.data);
    }
    if (entry.type !== 'message') continue;
    const { message } = entry;
    if (message.role === 'toolResult') answered.add(message.toolCallId);
    if (message.role === 'assistant')
      for (const block of message.content)
        if (block.type === 'toolCall')
          calls.push({ toolCallId: block.id, toolName: block.name });
  }
  return calls
    .filter(({ toolCallId }) => !answered.has(toolCallId))
    .map((call) => ({
      ...call,
      text: describe(
        effects.filter(({ toolCallId }) => toolCallId === call.toolCallId)
      ),
    }));
};
