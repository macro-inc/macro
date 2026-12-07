/**
 * How a skill run ended: one closed union. Only `failed` counts against a
 * skill's version; `blocked` is something outside the skill (the site is
 * down, a human check it couldn't pass, no access to a vault item), and
 * `needs_owner` waits on an answer from the owner.
 */
import { match } from 'ts-pattern';

/** What a run saw when it stopped, for the agent to check: never page text or a value. */
export type Evidence = {
  /** The page it was on. */
  readonly url?: string;
  readonly title?: string;
  /** What it saw, in plain words: "the form still shows 'Wrong password'". */
  readonly note?: string;
};

export type Outcome<Output> =
  | { readonly kind: 'ok'; readonly output: Output }
  | {
      readonly kind: 'blocked';
      readonly reason: string;
      readonly evidence?: Evidence;
    }
  | { readonly kind: 'needs_owner'; readonly question: string }
  | {
      readonly kind: 'failed';
      readonly error: string;
      readonly evidence?: Evidence;
    };

/** Every outcome but `ok`: how a run stops early. */
export type Stopped = Exclude<Outcome<never>, { readonly kind: 'ok' }>;

export type OutcomeKind = Outcome<unknown>['kind'];

export const ok = <Output>(output: Output): Outcome<Output> => ({
  kind: 'ok',
  output,
});

export const blocked = (reason: string, evidence?: Evidence): Stopped => ({
  kind: 'blocked',
  reason,
  ...(evidence === undefined ? {} : { evidence }),
});

export const needsOwner = (question: string): Stopped => ({
  kind: 'needs_owner',
  question,
});

export const failed = (error: string, evidence?: Evidence): Stopped => ({
  kind: 'failed',
  error,
  ...(evidence === undefined ? {} : { evidence }),
});

/**
 * The errors that stop a run with an outcome, by identity. A step deep in a
 * skill throws one (`stop`), and the runner turns it back into its outcome;
 * any other error a skill throws is a `failed`.
 */
const stops = new WeakMap<Error, Stopped>();

/** An error that ends the run with `outcome`: `throw stop(blocked('site down'))`. */
export const stop = (outcome: Stopped): Error => {
  const error = new Error(describeOutcome(outcome));
  stops.set(error, outcome);
  return error;
};

/** The outcome a thrown value stops the run with. */
export const stoppedBy = (thrown: unknown): Stopped => {
  if (thrown instanceof Error) {
    const outcome = stops.get(thrown);
    if (outcome !== undefined) return outcome;
    return failed(thrown.message);
  }
  return failed(String(thrown));
};

/** One line for a log or the agent: what happened, never the output's values. */
export const describeOutcome = (outcome: Outcome<unknown>): string =>
  match(outcome)
    .with({ kind: 'ok' }, () => 'ok')
    .with({ kind: 'blocked' }, ({ reason }) => `blocked: ${reason}`)
    .with({ kind: 'needs_owner' }, ({ question }) => `needs owner: ${question}`)
    .with({ kind: 'failed' }, ({ error }) => `failed: ${error}`)
    .exhaustive();
