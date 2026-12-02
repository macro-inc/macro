/**
 * The eval's arms: the teammate's brain, Pi, on a model. `pi` is the
 * package's own `brain` role (`behavior/agent/roles.json`), what a teammate
 * runs on; `pi:<provider>/<model>` puts another model in that role, at the
 * same thinking level, to compare. Each arm builds the package's real brain
 * with the real guards and tool host; the eval only measures it.
 */
import { join } from 'node:path';
import type { ModelRuntime } from '@earendil-works/pi-coding-agent';
import type { Agent } from '@macro-inc/muppet/core/agent';
import type { Guard } from '../behavior/agent/guard.ts';
import { agentPi } from '../behavior/agent/pi/index.ts';
import { modelChoice, modelName } from '../behavior/agent/pi/models.ts';
import {
  type Roles,
  roles,
  rolesOverrideFile,
} from '../behavior/agent/roles.ts';
import { packagedSkills } from '../behavior/agent/skills.ts';
import type { Trace } from '../behavior/agent/trace.ts';
import type { Profile } from '../behavior/agent/wake.ts';
import { conversationsSource } from '../behavior/capabilities/chat/entry.ts';
import { piSessions } from '../behavior/context/pi.ts';
import { sessionFiles } from '../behavior/context/sessions.ts';
import { startToolHost } from '../behavior/context/tool-host/index.ts';

/** An arm's name: `pi`, or `pi:<provider>/<model>`. */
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
        openSession: piSessions({
          runtime: inputs.models,
          agentDirectory: join(inputs.runDirectory, 'pi', 'agent'),
          skills: [packagedSkills],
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
        guards: inputs.guards,
        record: inputs.record,
        wakeId: inputs.wakeId,
        trace: inputs.trace,
        // Nobody takes over the screen in the eval: desktop calls are always the agent's.
        screenDriver: async () => 'agent',
        // As the live agent: a reply's request lists its conversation's messages already.
        shownInRequest: [conversationsSource],
      }),
    };
  };

const armOn = (name: ArmName, on: Roles): Arm => ({
  name,
  brain: 'pi',
  model: `${modelName(on.brain.model)} (${on.brain.thinking})`,
  build: pi(on),
});

/**
 * The arm a name asks for: `pi` on the package's roles, or `pi:<model>`
 * with that model in the brain role. Throws on a model that isn't one.
 */
export const arm = (name: ArmName): Arm => {
  const shipped = packageRoles();
  if (name === defaultArm) return armOn(name, shipped);
  const prefix = `${defaultArm}:`;
  if (!name.startsWith(prefix))
    throw new Error(
      `no arm ${name}: use ${defaultArm} or ${prefix}<provider>/<model>`
    );
  const chosen = modelChoice(name.slice(prefix.length));
  if (chosen.kind !== 'model') throw new Error(`arm ${name}: ${chosen.reason}`);
  return armOn(name, {
    ...shipped,
    brain: { ...shipped.brain, model: chosen.model },
  });
};
