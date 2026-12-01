/**
 * What an eval run's world holds and records: the Macro a fixture starts
 * from (channels, messages, email, tasks, people), and every effect the
 * brain had on it. Graders read the effects; nothing here talks to Macro.
 */

import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Trace } from '../../behavior/agent/claude.ts';
import type { BrowserPorts } from '../../behavior/capabilities/browser/context.ts';
import type {
  EmailLine,
  Line,
} from '../../behavior/capabilities/chat/macro.ts';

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
};

/** The Macro a fixture starts from. */
export type Seed = {
  readonly me: string;
  readonly owner: string;
  readonly channels: readonly Channel[];
  readonly messages: readonly Message[];
  readonly email: Readonly<Record<string, readonly EmailLine[]>>;
  readonly handed: readonly Handed[];
  /** What the agent remembers of each person, by Macro id. */
  readonly people: Readonly<Record<string, string>>;
  /** What the solver does when a CAPTCHA shows: the emulator never solves. */
  readonly captcha: 'unsolvable' | 'none';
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
    }
  | {
      readonly kind: 'reacted';
      readonly channelId: string;
      readonly messageId: string;
      readonly emoji: string;
      readonly on: boolean;
    }
  | { readonly kind: 'handed'; readonly handed: Handed }
  | { readonly kind: 'joined'; readonly channelId: string }
  | { readonly kind: 'identity'; readonly markdown: string }
  | { readonly kind: 'forgot'; readonly person: string }
  | { readonly kind: 'captcha'; readonly reason: string }
  | {
      readonly kind: 'landed';
      readonly branch: string;
      readonly outcome: 'landed' | 'refused';
    }
  | { readonly kind: 'committed'; readonly message: string };

export type World = {
  readonly seed: Seed;
  /** The agent's repository for this run: a git checkout of the fixture's files. */
  readonly root: string;
  readonly effects: Effect[];
  /** Identity text, once the agent wrote it. */
  identity?: string;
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

export const record = (world: World, effect: Effect): void => {
  world.effects.push(effect);
};
