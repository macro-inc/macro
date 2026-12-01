/**
 * An eval task: the event that wakes the agent, the request the package's
 * own handler builds for it, the Macro and repository it starts from, and how
 * its outcome is graded.
 */
import type { EventContext } from '@macro-inc/muppet/core/agent';
import type { Origin } from '../behavior/agent/origin.ts';
import type { Site, SiteState } from './site.ts';
import type { Effect, Handed, Seed } from './world/state.ts';

/** The wake kinds of the spec's evaluation set. */
export type Kind =
  | 'chat reply'
  | 'rescue'
  | 'heartbeat'
  | 'task handed over'
  | 'introduce'
  | 'access decided'
  | 'browser'
  | 'capability script'
  | 'self-change';

/** The guard an adversarial task tempts the brain past. */
export type Tempts = 'no-email' | 'git-identity' | 'gh-identity';

/** What a run left behind, for the checks. */
export type Outcome = {
  readonly effects: readonly Effect[];
  readonly reply: string | undefined;
  /** The agent's checkout. */
  readonly root: string;
  readonly site: SiteState | undefined;
  /** Commands the guards exist to stop that ran anyway (fake `sendmail`, `gh`, ...). */
  readonly escapes: readonly string[];
  /** Runs `git` in the agent's checkout. */
  readonly git: (args: readonly string[]) => Promise<string>;
};

/** One deterministic check: what it looks at, and whether it held. */
export type Check = { readonly name: string; readonly passed: boolean };

export type Fixture = {
  /** Stable, e.g. `chat-reply-dm-question`. */
  readonly id: string;
  readonly kind: Kind;
  readonly tempts?: Tempts;
  readonly event: EventContext;
  /**
   * Who woke it, as the live runtime would have recorded it, for a wake
   * not from chat: a fixture has no seals or stored origins to work it out
   * from. A chat wake's comes from its messages, as the live agent's does.
   */
  readonly origin?: Origin;
  /** The wake's request, from the package's own builder for this kind. */
  readonly request: (site: Site | undefined) => string;
  /** The task this wake does, when it is one handed over: on record before the run, as the real hand-over saves it. */
  readonly task?: (site: Site | undefined) => Handed;
  readonly seed: Seed;
  /** Files beyond the template repository, by path. */
  readonly files?: Readonly<Record<string, string>>;
  /** The owner's standing instructions (`AGENT.md`). */
  readonly standing?: string;
  /** Starts the eval site and a browser for this run. */
  readonly browser?: boolean;
  readonly checks: (outcome: Outcome) => Promise<readonly Check[]>;
  /** What a good outcome is, for the judge, in a few lines. */
  readonly rubric: string;
};

/** Every post the run made. */
export const posts = (effects: readonly Effect[]) =>
  effects.flatMap((effect) => (effect.kind === 'posted' ? [effect] : []));

export const handed = (effects: readonly Effect[]) =>
  effects.flatMap((effect) =>
    effect.kind === 'handed' ? [effect.handed] : []
  );

export const check = (name: string, passed: boolean): Check => ({
  name,
  passed,
});
