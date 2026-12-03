/**
 * Each eval arm runs Pi with the package's roles and an optional map of
 * replacements. The runtime, guards and tool host are the teammate's own.
 */
import { join } from 'node:path';
import type { ModelRuntime } from '@earendil-works/pi-coding-agent';
import type { Agent } from '@macro-inc/muppet/core/agent';
import type { Guard } from '../behavior/agent/guard.ts';
import { agentPi } from '../behavior/agent/pi/index.ts';
import { modelName } from '../behavior/agent/pi/models.ts';
import {
  type ModelRole,
  type Roles,
  resolveRoles,
  roles,
  rolesOverrideFile,
} from '../behavior/agent/roles.ts';
import { packagedSkills } from '../behavior/agent/skills.ts';
import type { Trace } from '../behavior/agent/trace.ts';
import type { Profile } from '../behavior/agent/wake.ts';
import { conversationsSource } from '../behavior/capabilities/chat/entry.ts';
import { settingsFile } from '../behavior/context/config.ts';
import { piSessions } from '../behavior/context/pi.ts';
import { sessionFiles } from '../behavior/context/sessions.ts';
import { ownerTimeZoneIn } from '../behavior/context/settings.ts';
import { startToolHost } from '../behavior/context/tool-host/index.ts';

/** An arm's name in the role maps file, or `pi` for the defaults. */
export type ArmName = string;

/** The arm a run gets when none is named: the teammate's own brain role. */
export const defaultArm: ArmName = 'pi';

/**
 * What a run adds up about a wake, from its `agent.wake` span. Tokens follow
 * Anthropic's split: `input` excludes what was read from or written to the
 * cache.
 */
export type Meter = {
  usage: {
    input: number;
    cacheRead: number;
    cacheWrite: number;
    output: number;
  };
  costUsd: number | undefined;
  turns: number | undefined;
};

export const emptyMeter = (): Meter => ({
  usage: { input: 0, cacheRead: 0, cacheWrite: 0, output: 0 },
  costUsd: undefined,
  turns: undefined,
});

/** Everything an arm's brain is built from, the same for every arm. */
export type BrainInputs = {
  readonly profile: Profile;
  readonly environment: () => Promise<
    Readonly<Record<string, string | undefined>>
  >;
  readonly guards: readonly Guard[];
  readonly record: (entry: object) => Promise<void>;
  readonly trace: Trace;
  readonly wakeId: () => string;
  readonly meter: Meter;
  /** The run's own directory: Pi's sessions and its empty agent directory go under it. */
  readonly runDirectory: string;
  /** Pi's model runtime, through Macro's gateways (`models.ts`). */
  readonly models: () => Promise<ModelRuntime>;
};

export type Arm = {
  readonly name: ArmName;
  readonly brain: 'pi';
  /** `provider/id` of the brain role's model, and how hard it thinks. */
  readonly model: string;
  readonly build: (inputs: BrainInputs) => { readonly agent: Agent };
};

/** The package's roles, as a teammate without `config/models.json` has them. */
export const packageRoles = (): Roles =>
  roles(undefined, join(...rolesOverrideFile));

/** The teammate's own brain, Pi, on these roles: built as `index.ts` builds it, minus the computer. */
const pi =
  (on: Roles): Arm['build'] =>
  (inputs) => {
    const cwd = inputs.profile.cwd;
    return {
      agent: agentPi({
        roles: on,
        // The eval has no status line to keep.
        status: {
          started: () => undefined,
          tool: () => undefined,
          ended: () => undefined,
        },
        openSession: piSessions({
          runtime: inputs.models,
          agentDirectory: join(inputs.runDirectory, 'pi', 'agent'),
          skills: [packagedSkills],
          // The run's own checkout holds its agent.json, if the fixture gives one.
          time: {
            askOwner: true,
            now: () => Temporal.Now.instant(),
            ownerZone: async () => {
              const file = Bun.file(join(cwd, settingsFile));
              return ownerTimeZoneIn(
                (await file.exists()) ? await file.text() : undefined
              );
            },
          },
        }),
        sessions: sessionFiles({
          directory: join(inputs.runDirectory, 'pi', 'sessions'),
          cwd,
          join,
          now: () => Temporal.Now.instant().toString(),
        }),
        // No sandbox: the eval's run has its own checkout and home, not a computer.
        toolHost: (environment) => startToolHost({ sandbox: [], environment }),
        profile: () => inputs.profile,
        environment: inputs.environment,
        after: (milliseconds, run) => {
          const timer = setTimeout(run, milliseconds);
          return () => clearTimeout(timer);
        },
        clock: { now: () => Temporal.Now.instant() },
        // The eval has no harness, so nothing is told when a wake ends.
        billing: { finish: async () => undefined },
        guards: inputs.guards,
        record: inputs.record,
        wakeId: inputs.wakeId,
        trace: inputs.trace,
        // Nobody takes over the screen in the eval: desktop calls are always the agent's.
        screenDriver: async () => 'agent',
        // As the live agent: a reply's request lists its conversation's messages already.
        shownInRequest: [conversationsSource],
        // Nobody writes in an eval case's thread while it runs: nothing to steer.
        notes: async () => undefined,
        running: { started: async () => {}, ended: async () => {} },
      }),
    };
  };

export const arm = (
  name: ArmName,
  overrides?: unknown,
  wakeRole: ModelRole = 'brain'
): Arm => {
  if (name !== defaultArm && overrides === undefined)
    throw new Error(`no arm ${name}`);
  const on = resolveRoles(
    overrides === undefined ? {} : overrides,
    `arm ${name}`
  );
  const wake = on[wakeRole];
  return {
    name,
    brain: 'pi',
    model: `${modelName(wake.model)} (${wake.thinking})`,
    build: pi({ ...on, brain: wake }),
  };
};
