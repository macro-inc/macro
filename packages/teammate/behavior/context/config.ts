import { type Caps, capsOf } from '../agent/budget.ts';
import type { Roles } from '../agent/roles.ts';
import { defaultPoolSize } from '../capabilities/jobs/digest.ts';
import { type McpCaps, mcpCapsOf } from '../capabilities/mcp/config.ts';
import type { Settings } from './settings.ts';

/**
 * The agent's settings that aren't secret. Everything that names a place, a person
 * or a limit is here, or in the `config.ts` of the area that owns it, so no
 * other code holds a path or an id of its own.
 */
export type Config = {
  /** This agent's repository: its settings, standing instructions, memory and state. */
  readonly root: string;
  /** The charter, appended to every run's system prompt. */
  readonly charter: string;
  /** Where agent-written scripts are written for as long as it takes to import them. */
  readonly scripts: string;
  /** The command line (`bin/agent`'s program), which runs each script in a process of its own. */
  readonly cli: string;
  /** How long a script may run before its process is stopped. */
  readonly scriptTimeoutMs: number;
  /** The tsconfig scripts are type-checked with, and the file that exports the `Script` type they are held to (the teammate package's). */
  readonly tsconfig: string;
  readonly scriptType: string;
  /** The agent's own settings file, `agent.json`. */
  readonly settings: string;
  /** Keys in `agent.json` this runtime doesn't know, and ignores. */
  readonly unknownSettings: readonly string[];
  /** The home directory of the user the agent runs as. */
  readonly home: string;
  /** The model and reasoning of each role (`agent/roles.ts`): the package's, under the teammate's `config/models.json`. */
  readonly roles: Roles;
  /** What one run, and one day of the owner's, may spend. */
  readonly budget: Caps;
  /** How many connected-app calls one wake, and one day of the owner's, may make. */
  readonly mcpCalls: McpCaps;
  /** How many jobs run at once. */
  readonly jobPool: number;
  /** Who the agent is in Macro, and who its owner is: the one `agent.json` names while they are on the team, else the team's owner (`agent/authority.ts`). Only the owner's id gives orders. */
  readonly me: string;
  readonly owner: string;
  /** The agent's git identity, which lives only in the environment of its processes. */
  readonly identity: { readonly name: string; readonly email: string };
  /**
   * The zone a wall-clock time means: the owner's day, not the machine's.
   * Macro's answer for the owner's zone as the agent's process started
   * (`context/owner-time-zone.ts`), UTC while Macro knows none; a change
   * takes a restart.
   */
  readonly timeZone: string;
  /**
   * Retention: days a per-run log is kept, lines kept in a JSONL log or a
   * channel's history, and days of detail (failures, wakes) kept before it
   * is folded into the daily rollup.
   */
  readonly keep: {
    readonly logDays: number;
    readonly logLines: number;
    readonly historyLines: number;
    readonly detailDays: number;
  };
};

const charterFile = 'AGENT.md';
const scriptsDirectory = '.scripts';
const cliFile = 'cli.ts';
const minute = 60_000;
const tsconfigFile = 'tsconfig.json';
const behaviorFile = 'index.ts';
/** The agent's settings file, beside its code. */
export const settingsFile = 'agent.json';

export const config = ({
  root,
  behavior,
  home,
  join,
  settings,
  roles,
  unknownSettings = [],
  owner = () => settings.owner,
  timeZone = () => 'UTC',
}: {
  readonly root: string;
  /** The teammate package's behavior directory, where its code is. */
  readonly behavior: string;
  readonly home: string;
  readonly join: (...parts: readonly string[]) => string;
  readonly settings: Settings;
  readonly roles: Roles;
  /** Keys in `agent.json` this runtime doesn't know; none when not given. */
  readonly unknownSettings?: readonly string[];
  /** Who gives orders now; the owner `agent.json` names when not given. */
  readonly owner?: () => string;
  /** The zone of the owner's day; UTC when not given. */
  readonly timeZone?: () => string;
}): Config => ({
  root,
  charter: join(root, charterFile),
  scripts: join(root, scriptsDirectory),
  cli: join(root, cliFile),
  scriptTimeoutMs: 10 * minute,
  tsconfig: join(root, tsconfigFile),
  scriptType: join(behavior, behaviorFile),
  settings: join(root, settingsFile),
  unknownSettings,
  home,
  roles,
  budget: capsOf(settings),
  mcpCalls: mcpCapsOf(settings),
  jobPool: settings.jobPool ?? defaultPoolSize,
  me: settings.me,
  get owner() {
    return owner();
  },
  identity: { name: settings.name, email: settings.email },
  get timeZone() {
    return timeZone();
  },
  keep: { logDays: 30, logLines: 5000, historyLines: 1000, detailDays: 14 },
});
