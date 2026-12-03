import { z } from 'zod';

/**
 * What makes this agent this agent and no other, apart from its secrets: who
 * it is in Macro, who owns it, and the name it commits under. It is a file in
 * the repository, `agent.json`, written by `bin/setup` and the agent's own to
 * change, e.g. when its owner gives it a name. A key it doesn't know stops
 * the agent at startup: the model and reasoning live in `config/models.json`.
 */
export const Settings = z.strictObject({
  /** The owner's Macro id, e.g. `macro|you@example.com`. Only this id gives orders. */
  owner: z.string().startsWith('macro|'),
  /** The agent's own Macro id: the account its API key belongs to. */
  me: z.string().startsWith('macro|'),
  /** The name and email the agent commits under. The name is also what it answers to on a call. */
  name: z.string().min(1),
  email: z.string().min(1),
  /** The zone a wall-clock time means: the owner's day, not the machine's. An IANA zone. */
  timeZone: z.string().min(1),
  /** The most one run may spend, in USD; 5 if unset (`behavior/agent/budget.ts`). */
  budgetUsdPerRun: z.number().positive().optional(),
  /** The most the owner's day may spend, in USD; no wake starts past it until the next day. 50 if unset. */
  budgetUsdPerDay: z.number().positive().optional(),
  /** The most connected-app calls one wake may make; 200 if unset (`behavior/capabilities/mcp/config.ts`). */
  mcpCallsPerWake: z.number().int().positive().optional(),
  /** The most connected-app calls the owner's day may make; 2000 if unset. */
  mcpCallsPerDay: z.number().int().positive().optional(),
  /** How many of its jobs run at once (one of them on the computer at most); 3 if unset. */
  jobPool: z.number().int().min(1).max(10).optional(),
  // TODO(migration 01): Remove these keys after existing teammate repositories
  // have applied the agent.json model-role cleanup.
  model: z.unknown().optional(),
  thinking: z.unknown().optional(),
});
export type Settings = Omit<z.infer<typeof Settings>, 'model' | 'thinking'>;

const parsedJson = (text: string, file: string): unknown => {
  try {
    return JSON.parse(text);
  } catch (cause) {
    // JSON.parse's own message quotes the file's text: this one names the file alone.
    throw new Error(`${file} is not valid JSON`, { cause });
  }
};

/**
 * The settings in a file's text. Throws, saying how to make the file, if
 * there is none or it is wrong; the message names the file and keys, never
 * a value.
 */
export const parseSettings = (
  text: string | undefined,
  file: string,
  reportLegacy?: (keys: readonly string[]) => void
): Settings => {
  if (text === undefined)
    throw new Error(`${file} is missing: run bin/setup to create it`);
  const parsed = Settings.safeParse(parsedJson(text, file));
  if (!parsed.success)
    throw new Error(`${file} is not valid: ${parsed.error.message}`);
  const { model, thinking, ...settings } = parsed.data;
  const legacy = [
    ...(model === undefined ? [] : ['model']),
    ...(thinking === undefined ? [] : ['thinking']),
  ];
  if (legacy.length > 0) reportLegacy?.(legacy);
  return settings;
};
