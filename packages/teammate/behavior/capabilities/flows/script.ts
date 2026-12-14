/**
 * What a flow's script is given, and the helpers that keep a dry run dry.
 *
 * A version's script exports `main(args)`. An api flow's script reads
 * `args.api`; a browser flow's also gets `args.page`, a Playwright page in a
 * context of its own, signed in by the flow's cookie jar. It starts:
 *
 *     import type { BrowserFlowArgs } from '@macro-inc/teammate/capabilities/flows';
 *     export const main = async ({ input, page, write }: BrowserFlowArgs) => { ... };
 *
 * Writes go through the helpers: `api.request` with any method but GET or
 * HEAD, and `write(what, act)` around a browser step that changes
 * something. In a dry run the first write stops the run, and the run says
 * what it would have done. Pure: the engine gives these their wire.
 */
import type { Page } from 'playwright-core';
import type { HttpAnswer, HttpMethod } from '../credentials/runtime.ts';

/** A request with one of the flow's vault items, named as the flow names it. */
export type FlowRequest = {
  /** The name the flow gives the item (`credentials` in its definition). */
  readonly credential: string;
  /** An https URL on one of the item's pinned hosts. */
  readonly url: string;
  /** GET unless given; POST when `json` or `body` is. */
  readonly method?: HttpMethod;
  readonly headers?: Readonly<Record<string, string>>;
  readonly json?: unknown;
  readonly body?: string;
};

export type FlowApi = {
  readonly request: (request: FlowRequest) => Promise<HttpAnswer>;
};

/** What a dry run would have done next: the first write it stopped at. */
export type WouldDo = { readonly what: string };

export type FlowArgs<P> = {
  readonly input: Readonly<Record<string, unknown>>;
  readonly dryRun: boolean;
  readonly api: FlowApi;
  /** Runs `act`, a step that changes something; in a dry run stops the run there instead, saying `what`. */
  readonly write: <Value>(
    what: string,
    act: () => Promise<Value>
  ) => Promise<Value>;
  /** Ends the run as signed out (a login wall the page check missed): the engine signs in again and retries once. */
  readonly signedOut: (why: string) => never;
  /** A browser flow's page; none for an api flow. */
  readonly page: P | undefined;
};

export type ApiFlowArgs = FlowArgs<Page>;
export type BrowserFlowArgs = FlowArgs<Page> & { readonly page: Page };

/** What a version's script exports, as the engine calls it. */
export type FlowModule<P> = {
  readonly main: (args: FlowArgs<P>) => Promise<unknown>;
};

/** What an api flow's script must export: `saveFlow` checks it. */
export type ApiFlowModule = {
  readonly main: (args: ApiFlowArgs) => Promise<unknown>;
};

/** What a browser flow's script must export: `saveFlow` checks it. */
export type BrowserFlowModule = {
  readonly main: (args: BrowserFlowArgs) => Promise<unknown>;
};

/** This module, which a script's check imports its types from. */
export const scriptTypes = import.meta.path;

/** Why a run stopped before its script finished: a dry run's first write, or a lost session. */
export type Signal =
  | { readonly kind: 'dry-run'; readonly wouldDo: WouldDo }
  | { readonly kind: 'signed-out'; readonly why: string };

const signals = new WeakMap<Error, Signal>();

/** An error that carries a signal, so it passes through the script's own code. */
export const signalError = (signal: Signal): Error => {
  const error = new Error(
    signal.kind === 'dry-run'
      ? `dry run: stopped before ${signal.wouldDo.what}`
      : `signed out: ${signal.why}`
  );
  signals.set(error, signal);
  return error;
};

/** The signal an error carries, if it is one. */
export const signalOf = (error: unknown): Signal | undefined =>
  error instanceof Error ? signals.get(error) : undefined;

/** Methods that only read. Anything else is a write. */
const readMethods: readonly string[] = ['GET', 'HEAD'];

export const isWrite = (method: HttpMethod): boolean =>
  !readMethods.includes(method);

/** Statuses that mean the session or token is gone. */
const signedOutStatuses: readonly number[] = [401];

/** A URL as a log or a dry run may say it: no query, no fragment. */
export const bareUrl = (text: string): string => {
  if (!URL.canParse(text)) return '[not a URL]';
  const url = new URL(text);
  return `${url.origin}${url.pathname}`;
};

/**
 * The api a script is given. In a dry run a write is never sent: the run
 * stops there and says what it would have sent. A 401 means the item's
 * value no longer works: the run stops, signed out.
 */
export const flowApi = ({
  send,
  dryRun,
}: {
  readonly send: (request: FlowRequest) => Promise<HttpAnswer>;
  readonly dryRun: boolean;
}): FlowApi => ({
  request: async (given) => {
    const hasBody = given.json !== undefined || given.body !== undefined;
    const method: HttpMethod = given.method ?? (hasBody ? 'POST' : 'GET');
    if (dryRun && isWrite(method))
      throw signalError({
        kind: 'dry-run',
        wouldDo: { what: `${method} ${bareUrl(given.url)}` },
      });
    const answer = await send({ ...given, method });
    if (signedOutStatuses.includes(answer.status))
      throw signalError({
        kind: 'signed-out',
        why: `${method} ${bareUrl(given.url)} answered ${answer.status}`,
      });
    return answer;
  },
});

/** The `write` a script is given: the step runs, or in a dry run the run stops before it. */
export const writeGate =
  (dryRun: boolean) =>
  <Value>(what: string, act: () => Promise<Value>): Promise<Value> =>
    dryRun
      ? Promise.reject(signalError({ kind: 'dry-run', wouldDo: { what } }))
      : act();

export const signedOut = (why: string): never => {
  throw signalError({ kind: 'signed-out', why });
};
