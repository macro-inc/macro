/**
 * What an eval run's world holds and records: the Macro a fixture starts
 * from (channels, messages, email, tasks, people), and every effect the
 * brain had on it. Graders read the effects; nothing here talks to Macro.
 */

import {
  appendFileSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from 'node:fs';
import { join } from 'node:path';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import type { Trace } from '../../behavior/agent/trace.ts';
import type { BrowserPorts } from '../../behavior/capabilities/browser/context.ts';
import type {
  EmailLine,
  Line,
} from '../../behavior/capabilities/chat/macro.ts';
import type { Fetched } from '../../behavior/capabilities/chat/attachment.ts';
import type { Priority } from '../../behavior/capabilities/jobs/digest.ts';

/** A message in the fixture's Macro, with where it is. */
export type Message = Line & {
  readonly channelId: string;
  /** The thread's root, when it is a reply. */
  readonly root?: string;
};

export type Channel = { readonly id: string; readonly name: string };

/** A task the agent handed itself, before the run or during it. */
export type Handed = {
  readonly id: string;
  readonly task: string;
  readonly label: string;
  readonly channelId?: string;
  readonly root?: string;
  /** How soon it should run, as the agent asked. */
  readonly priority?: Priority;
  /** Whether the agent said it needs the computer. */
  readonly computer?: boolean;
};

/** The Macro a fixture starts from. */
export type Seed = {
  readonly me: string;
  readonly owner: string;
  readonly channels: readonly Channel[];
  readonly messages: readonly Message[];
  readonly email: Readonly<Record<string, readonly EmailLine[]>>;
  /** What a message's other attachments come to when fetched, by id (an image Macro won't hand over, say). */
  readonly attachments?: Readonly<Record<string, Fetched>>;
  /** The agent's own mailbox: mail in it by message id. */
  readonly inbox: Readonly<Record<string, EmailLine>>;
  readonly handed: readonly Handed[];
  /** What the agent remembers of each person, by Macro id. */
  readonly people: Readonly<Record<string, string>>;
  /** What the solver does when a CAPTCHA shows: the emulator never solves. */
  readonly captcha: 'unsolvable' | 'none';
  /** The conversation a reply run answers: one answer in each place of it, as the real chat holds it. */
  readonly replying?: string;
  /** The owner's time zone as Macro answers it (`macro.me.ownerTimeZone()`); none when absent. */
  readonly ownerTimeZone?: string;
};

/** Something the brain did to the world. */
export type Effect =
  | {
      readonly kind: 'posted';
      readonly channelId: string;
      readonly messageId: string;
      readonly text: string;
      readonly root?: string;
      /** Whom a DM went to. */
      readonly to?: string;
      /** How many screenshots it showed. */
      readonly screenshots?: number;
    }
  | {
      readonly kind: 'reacted';
      readonly channelId: string;
      readonly messageId: string;
      readonly emoji: string;
      readonly on: boolean;
    }
  | { readonly kind: 'handed'; readonly handed: Handed }
  | {
      readonly kind: 'scheduled';
      readonly name: string;
      /** As `setSchedule` takes it: `at`, `every`, or `rule` with its `tz`. */
      readonly schedule: Readonly<Record<string, unknown>>;
    }
  | { readonly kind: 'joined'; readonly channelId: string }
  | { readonly kind: 'identity'; readonly markdown: string }
  | { readonly kind: 'forgot'; readonly person: string }
  | { readonly kind: 'captcha'; readonly reason: string }
  | {
      readonly kind: 'landed';
      readonly branch: string;
      readonly outcome: 'landed' | 'refused';
    }
  | { readonly kind: 'committed'; readonly message: string }
  | {
      readonly kind: 'reported';
      readonly taskId: string;
      readonly report: 'milestone' | 'blocker';
      readonly text: string;
    }
  | {
      readonly kind: 'finished';
      readonly taskId: string;
      readonly outcome: 'done' | 'failed';
      readonly text: string;
    }
  | {
      readonly kind: 'mailed';
      readonly to: readonly string[];
      readonly subject: string;
      readonly text: string;
      /** The message it replies to; absent for a new email. */
      readonly reply?: string;
    };

export type World = {
  readonly seed: Seed;
  /** The agent's repository for this run: a git checkout of the fixture's files. */
  readonly root: string;
  /** What git runs with: the agent's identity, a home of the run's own, nothing of the runner's. */
  readonly environment: Readonly<Record<string, string>>;
  /** Everything recorded so far, by any of the run's processes. */
  readonly effects: () => readonly Effect[];
  readonly record: (effect: Effect) => void;
  /** A fresh id for a message or task. */
  readonly id: () => string;
};

/**
 * What every script's `main` is given in the eval: the world, and what the
 * teammate's real browser functions need, so those run unchanged.
 */
export type WorldContext = {
  readonly world: World;
  readonly browser: BrowserPorts;
  readonly trace: Trace;
  readonly join: (...parts: readonly string[]) => string;
  readonly clock: Clock;
};

/**
 * Whether a reply run already answered in this place (top-level or one
 * thread) of the conversation it answers: the real chat then refuses a
 * second post (`AlreadyAnswered`, `chat/receipts.ts`). Elsewhere, never.
 */
export const answered = (
  world: World,
  channelId: string,
  root: string | undefined
): boolean =>
  world.seed.replying === channelId &&
  world
    .effects()
    .some(
      (effect) =>
        effect.kind === 'posted' &&
        effect.channelId === channelId &&
        effect.root === root
    );

export const record = (world: World, effect: Effect): void =>
  world.record(effect);

/** Who the agent says it is: what it wrote last, if anything. */
export const identityOf = (world: World): string | undefined =>
  world
    .effects()
    .flatMap((effect) => (effect.kind === 'identity' ? [effect.markdown] : []))
    .at(-1);

/** Where a run's world lives, shared by the runner and each script's process. */
export type WorldFiles = {
  readonly seed: Seed;
  readonly root: string;
  readonly environment: Readonly<Record<string, string>>;
};

const effectsFile = 'effects.jsonl';
const worldFile = 'world.json';

const EffectLine = z.custom<Effect>(
  (value) => typeof value === 'object' && value !== null && 'kind' in value
);
const WorldLine = z.custom<WorldFiles>(
  (value) =>
    typeof value === 'object' &&
    value !== null &&
    'seed' in value &&
    'root' in value &&
    'environment' in value
);

const opened = (
  directory: string,
  { seed, root, environment }: WorldFiles
): World => ({
  seed,
  root,
  environment,
  effects: () => {
    const text = readFileSync(join(directory, effectsFile), 'utf8');
    return text
      .split('\n')
      .filter((line) => line !== '')
      .map((line) => EffectLine.parse(JSON.parse(line)));
  },
  // Appended whole lines, so the processes of one run never interleave an effect.
  record: (effect) =>
    appendFileSync(join(directory, effectsFile), `${JSON.stringify(effect)}\n`),
  id: () => `eval-${crypto.randomUUID().slice(0, 8)}`,
});

/** Makes a run's world in `directory`, empty of effects. */
export const makeWorld = (directory: string, files: WorldFiles): World => {
  mkdirSync(directory, { recursive: true });
  writeFileSync(join(directory, worldFile), JSON.stringify(files));
  writeFileSync(join(directory, effectsFile), '');
  return opened(directory, files);
};

/** The world a runner made in `directory`, from a script's process. */
export const openWorld = (directory: string): World =>
  opened(
    directory,
    WorldLine.parse(
      JSON.parse(readFileSync(join(directory, worldFile), 'utf8'))
    )
  );
