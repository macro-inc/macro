import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import { ensureInternal } from '../heartbeat/schedules.ts';
import type { Random } from '../tools/secrets.ts';
import type { WorkLogPorts } from '../work-log/context.ts';
import type { Clipboard } from './clipboard.ts';
import { pollEvery, pollSchedule } from './config.ts';
import type { Vault } from './vault.ts';

/** What the secrets area adds to the context, under one name: the vault, the clipboard, and its polling. */
export type SecretsPorts = {
  readonly vault: Vault;
  readonly clipboard: Clipboard;
  /** Milliseconds on a clock that only goes forward (performance.now), for timing a code's round trip. */
  readonly monotonic: () => number;
  /** Randomness for a password made for a new item (`{ generated: true }`). */
  readonly random: Random;
  /** The schedule that checks pending access requests: on while any is pending. */
  readonly polling: {
    readonly ensure: () => Promise<void>;
    readonly stop: () => Promise<void>;
  };
  /** Where a sign-in is logged for people. */
  readonly workLog: WorkLogPorts;
  /**
   * Hints from the vault that a request card was answered/declined or an
   * access request was resolved, as they arrive. Empty in a script's process.
   */
  readonly answers: () => AsyncIterable<AnswerHint>;
  /** A conversation's link in the Macro web app. */
  readonly link: (channelId: string) => Promise<string>;
};

/**
 * The vault's hint that a request card was answered or an access request was
 * resolved: an object, so the wake it starts can be found by it.
 */
export type AnswerHint =
  | { readonly kind?: 'credential_request'; readonly requestId: string }
  | {
      readonly kind: 'access_request';
      readonly itemId: string;
      readonly requestId: string;
    };

/** Polling as a standing schedule: set while anything is pending, removed when nothing is. */
export const polling = (
  schedules: Pick<Schedules, 'set' | 'list' | 'remove' | 'pause'>
): SecretsPorts['polling'] => {
  const listed = async () =>
    (await schedules.list()).some(({ name }) => name === pollSchedule);
  return {
    ensure: () =>
      ensureInternal(schedules, pollSchedule, {
        every: pollEvery,
        why: 'Asks the vault whether the owner has decided on access the agent requested.',
      }),
    stop: async () => {
      if (await listed()) await schedules.remove(pollSchedule);
    },
  };
};
