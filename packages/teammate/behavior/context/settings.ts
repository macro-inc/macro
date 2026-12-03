import { timeZone } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { fill } from '../prompt/fill.ts';
import sectionText from './settings.md' with { type: 'text' };

/**
 * What makes this agent this agent and no other, apart from its secrets: who
 * it is in Macro, who owns it, and the name it commits under. It is a file in
 * the repository, `agent.json`, written by `bin/setup` and the agent's own to
 * change, e.g. when its owner gives it a name. The model and reasoning live
 * in `config/models.json`.
 *
 * A key it doesn't know is ignored and reported (`parseSettings`), never a
 * reason not to start: the template a new agent's `agent.json` is rendered
 * from is built into the harness, which can be newer than the runtime on the
 * computer's image, so a key added there must not stop an older runtime.
 */
export const Settings = z.object({
  /** The owner's Macro id, e.g. `macro|you@example.com`. Only this id gives orders. */
  owner: z.string().startsWith('macro|'),
  /** The agent's own Macro id: the account its API key belongs to. */
  me: z.string().startsWith('macro|'),
  /** The name and email the agent commits under. The name is also what it answers to on a call. */
  name: z.string().min(1),
  email: z.string().min(1),
  /**
   * The owner's time zone, an IANA name, once they have said which it is
   * (`setOwnerTimeZone`): the zone a wall-clock time means, and the owner's
   * day. Missing, or `UTC` (what Create writes before anyone has asked),
   * means not known yet; an owner on UTC is `Etc/UTC`. See `ownerTimeZone`.
   */
  timeZone: z.string().min(1).optional(),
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

/** The settings a file holds, and the keys in it this runtime doesn't know, which it ignores. */
export type ParsedSettings = {
  readonly settings: Settings;
  readonly unknownKeys: readonly string[];
};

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
): ParsedSettings => {
  if (text === undefined)
    throw new Error(`${file} is missing: run bin/setup to create it`);
  const json = parsedJson(text, file);
  const parsed = Settings.safeParse(json);
  if (!parsed.success)
    throw new Error(`${file} is not valid: ${parsed.error.message}`);
  const { model, thinking, ...settings } = parsed.data;
  const legacy = [
    ...(model === undefined ? [] : ['model']),
    ...(thinking === undefined ? [] : ['thinking']),
  ];
  if (legacy.length > 0) reportLegacy?.(legacy);
  const keys =
    typeof json === 'object' && json !== null ? Object.keys(json) : [];
  const unknownKeys = keys.filter((key) => !Object.hasOwn(Settings.shape, key));
  return { settings, unknownKeys };
};

/**
 * What the heartbeat tells the agent about its `agent.json`: the keys this
 * runtime ignores, or nothing.
 */
export const settingsSection = (unknownKeys: readonly string[]): string =>
  unknownKeys.length === 0
    ? ''
    : fill(sectionText, { keys: unknownKeys.join(', ') });

/** What Create writes for `timeZone` (`crates/agent_git`) before the owner has said where they are. */
const notAskedYet = 'UTC';

/**
 * `name`'s canonical IANA id (`america/new_york` is `America/New_York`), or
 * undefined for anything that is no zone a person lives in: a misspelling,
 * or a fixed offset such as `+05:00`, which knows no daylight saving.
 */
const canonicalZone = (name: string): string | undefined => {
  try {
    const canonical = timeZone(name);
    return /^[+-]/.test(canonical) ? undefined : canonical;
  } catch {
    return undefined;
  }
};

/**
 * The owner's time zone as `agent.json` records it, canonical, or undefined
 * while it isn't known: missing, Create's `UTC` (in any case), or no zone.
 * The one source of the owner's zone: the owner's day (`Config.timeZone`)
 * and every prompt's `<current_time>` read it.
 */
export const ownerTimeZone = (
  recorded: string | undefined
): string | undefined => {
  const canonical =
    recorded === undefined ? undefined : canonicalZone(recorded);
  return canonical === notAskedYet ? undefined : canonical;
};

const ZoneOnly = z.object({ timeZone: z.string().optional() });

/**
 * The owner's time zone in `agent.json`'s text, read as each prompt starts,
 * so one recorded mid-run is shown at once. Undefined for a file that is
 * missing or isn't JSON, as for a zone that isn't known.
 */
export const ownerTimeZoneIn = (
  text: string | undefined
): string | undefined => {
  if (text === undefined) return undefined;
  try {
    const parsed = ZoneOnly.safeParse(JSON.parse(text));
    return parsed.success ? ownerTimeZone(parsed.data.timeZone) : undefined;
  } catch {
    return undefined;
  }
};

/**
 * `agent.json`'s text with the owner's time zone set to `name`, canonical,
 * every other key kept. UTC is written `Etc/UTC`, since a bare `UTC` means
 * not asked yet. Throws for a name that is no zone a person lives in, or a
 * file that isn't a JSON object.
 */
export const withOwnerTimeZone = (
  text: string | undefined,
  name: string
): string => {
  const canonical = canonicalZone(name);
  if (canonical === undefined)
    throw new Error(
      `${name} is not a time zone: give an IANA name, such as America/New_York`
    );
  const settings = z
    .record(z.string(), z.unknown())
    .parse(text === undefined ? {} : JSON.parse(text));
  const recorded = canonical === notAskedYet ? 'Etc/UTC' : canonical;
  return `${JSON.stringify({ ...settings, timeZone: recorded }, null, 2)}\n`;
};
