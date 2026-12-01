import { z } from 'zod';
import { modelChoice, thinkingLevels } from '../agent/pi/models.ts';

/**
 * What makes this agent this agent and no other, apart from its secrets: who
 * it is in Macro, who owns it, and the name it commits under. It is a file in
 * the repository, `agent.json`, written by `bin/setup` and the agent's own to
 * change, e.g. when its owner gives it a name.
 */
export const Settings = z.object({
  /** The owner's Macro id, e.g. `macro|you@example.com`. Only this id gives orders. */
  owner: z.string().startsWith('macro|'),
  /** The agent's own Macro id: the account its API key belongs to. */
  me: z.string().startsWith('macro|'),
  /** The name and email the agent commits under. The name is also what it answers to on a call. */
  name: z.string().min(1),
  email: z.string().min(1),
  /** The zone a wall-clock time means: the owner's day, not the machine's. An IANA zone. */
  timeZone: z.string().min(1),
  /** The model every wake runs on, by provider: e.g. `anthropic/claude-sonnet-5-5`. */
  model: z.string().transform((text, context) => {
    const chosen = modelChoice(text);
    if (chosen.kind === 'model') return chosen.model;
    context.addIssue({ code: 'custom', message: chosen.reason });
    return z.NEVER;
  }),
  /** How hard each wake's model reasons (`thinkingLevels`); low unless this teammate says otherwise. */
  thinking: z.enum(thinkingLevels).default('low'),
  /** The most one run may spend, in USD; 5 if unset (`behavior/agent/budget.ts`). */
  budgetUsdPerRun: z.number().positive().optional(),
  /** The most the owner's day may spend, in USD; no wake starts past it until the next day. 50 if unset. */
  budgetUsdPerDay: z.number().positive().optional(),
});
export type Settings = z.infer<typeof Settings>;

/** The settings in a file's text. Throws, saying how to make the file, if there is none or it is wrong. */
export const parseSettings = (
  text: string | undefined,
  file: string
): Settings => {
  if (text === undefined)
    throw new Error(`${file} is missing: run bin/setup to create it`);
  const parsed = Settings.safeParse(JSON.parse(text));
  if (!parsed.success)
    throw new Error(`${file} is not valid: ${parsed.error.message}`);
  return parsed.data;
};
