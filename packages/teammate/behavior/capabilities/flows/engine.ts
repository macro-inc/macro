/**
 * Running a flow: one version's script, given its api, its write gate and,
 * for a browser flow, a page signed in by the flow's cookie jar. A lost
 * session signs in again once (a fresh jar from your own signed-in
 * browser) and retries; a second, or a flow that can't sign in by itself,
 * is a person's step, and the flow is parked. Every run is one line of the
 * log. Pure over its ports: the real ones are in `context.ts`.
 */
import { isoText } from '@macro-inc/muppet/utilities/time';
import { maskSecretsInJson } from '../../redaction/index.ts';
import type { HttpAnswer, HttpRequest } from '../credentials/runtime.ts';
import { loggedError, type RunEntry, type RunOutcome } from './log.ts';
import {
  currentVersion,
  type FlowDefinition,
  type FlowIndex,
  type FlowVersion,
  inputProblems,
  type Parked,
  versionOf,
} from './model.ts';
import {
  type FlowModule,
  type FlowRequest,
  flowApi,
  signalOf,
  signedOut,
  writeGate,
} from './script.ts';
import type { FlowStore } from './store.ts';

/** A page in a context of the run's own, signed in by the flow's cookie jar. */
export type Session<P> = {
  readonly page: P;
  /** Whether the page is on the flow's login URL: the session is gone. */
  readonly atLogin: () => Promise<boolean>;
  readonly close: () => Promise<void>;
};

/** What taking a cookie jar from your own browser came to. */
export type JarCapture =
  | {
      readonly kind: 'captured';
      readonly cookies: number;
      /** When its first cookie with an expiry runs out; none when none has one. */
      readonly expiresAt?: string;
    }
  /** Your browser has no cookies for the flow's hosts: it isn't signed in there. */
  | { readonly kind: 'empty' };

/** Something parked for later: a person must act before the flow works again. */
export type ParkItem = {
  readonly flow: string;
  readonly goal: string;
  readonly version: number;
  readonly reason: Parked['reason'];
};

export type EnginePorts<P> = {
  readonly clock: { readonly now: () => Temporal.Instant };
  /** A new run id. */
  readonly id: () => string;
  readonly store: FlowStore;
  /** sha256 of a script's text. */
  readonly hash: (text: string) => string;
  /** Loads a version's script, checked when it was saved. */
  readonly load: (file: string) => Promise<FlowModule<P>>;
  /** The flow's names for its vault items that can't be used now. */
  readonly unusable: (
    credentials: FlowDefinition['credentials']
  ) => Promise<readonly string[]>;
  /** Sends a request with a vault item's value, which never comes back. */
  readonly request: (input: HttpRequest) => Promise<HttpAnswer>;
  /** A page signed in by the flow's jar; none while it has no jar, or it ran out. */
  readonly session: (
    name: string,
    definition: FlowDefinition
  ) => Promise<Session<P> | undefined>;
  /** Takes a fresh jar for the flow's hosts from your own signed-in browser. */
  readonly captureJar: (
    name: string,
    definition: FlowDefinition
  ) => Promise<JarCapture>;
  /** Parks it as a later task of your own that messages nobody; its id. */
  readonly park: (item: ParkItem) => Promise<string | undefined>;
};

export type RunInput = {
  readonly name: string;
  readonly input?: Readonly<Record<string, unknown>>;
  readonly dryRun?: boolean;
  /** A version other than the current one: an old one, or a repair being tested. */
  readonly version?: number;
  /** The failing run a repair's test run is for. */
  readonly testing?: string;
};

/** What a run came to, as the agent reads it. */
export type RunResult = {
  readonly runId: string;
  readonly flow: string;
  readonly version: number;
  readonly outcome: RunOutcome;
  /** What the script returned, secrets masked. */
  readonly output?: unknown;
  readonly wouldDo?: string;
  readonly errorClass?: string;
  readonly errorMessage?: string;
  readonly missing?: readonly string[];
  /** It is parked: a person must act first. Do the errand the old way. */
  readonly parked?: Parked;
  /** It failed: do the errand the old way, then `repairFlow` with this run's id. */
  readonly repair?: { readonly failingRunId: string; readonly from: number };
};

const millisecondsBetween = (
  start: Temporal.Instant,
  end: Temporal.Instant
): number => end.since(start).total('milliseconds');

type Attempted = {
  readonly outcome: RunOutcome;
  readonly retries: number;
  readonly reauth: boolean;
  readonly output?: unknown;
  readonly wouldDo?: string;
  readonly error?: {
    readonly errorClass: string;
    readonly errorMessage: string;
  };
  readonly missing?: readonly string[];
};

/** Runs one version's script: its attempts, sign-in and retry. Never throws. */
const attempt = async <P>(
  ports: EnginePorts<P>,
  name: string,
  version: FlowVersion,
  input: Readonly<Record<string, unknown>>,
  dryRun: boolean
): Promise<Attempted> => {
  const { definition } = version;
  const failed = (error: unknown, retries = 0, reauth = false): Attempted => ({
    outcome: 'failed',
    retries,
    reauth,
    error: loggedError(error),
  });

  const missing = await ports.unusable(definition.credentials);
  if (missing.length > 0)
    return {
      outcome: 'missing-credential',
      retries: 0,
      reauth: false,
      missing,
    };

  const file = ports.store.paths(name).script(version.version);
  const source = await ports.store.script(name, version.version);
  if (source === undefined)
    return failed(new Error(`version ${version.version} has no script`));
  if (ports.hash(source) !== version.scriptHash)
    return failed(
      new Error(
        `version ${version.version}'s script changed since it was saved: save the change as a new version`
      )
    );
  let module: FlowModule<P>;
  try {
    module = await ports.load(file);
  } catch (error) {
    return failed(error);
  }

  const send = (request: FlowRequest): Promise<HttpAnswer> => {
    const credential = definition.credentials[request.credential];
    if (credential === undefined)
      throw new Error(
        `${request.credential} isn't one of this flow's credentials: name it in its definition`
      );
    const { credential: _name, ...rest } = request;
    return ports.request({ ...rest, credential });
  };

  let reauth = false;
  const signIn = async (): Promise<boolean> => {
    if (definition.kind !== 'browser' || definition.reauth !== 'browser-jar')
      return false;
    reauth = true;
    const captured = await ports.captureJar(name, definition);
    return captured.kind === 'captured';
  };

  for (let retries = 0; ; retries++) {
    let session: Session<P> | undefined;
    try {
      if (definition.kind === 'browser') {
        session = await ports.session(name, definition);
        if (session === undefined && retries === 0 && (await signIn()))
          session = await ports.session(name, definition);
        if (session === undefined)
          return { outcome: 'needs-human', retries, reauth };
      }
      const output = await module.main({
        input,
        dryRun,
        api: flowApi({ send, dryRun }),
        write: writeGate(dryRun),
        signedOut,
        page: session?.page,
      });
      return {
        outcome: 'ok',
        retries,
        reauth,
        output: maskSecretsInJson(output).value,
      };
    } catch (error) {
      const signal = signalOf(error);
      if (signal?.kind === 'dry-run')
        return {
          outcome: 'dry-run',
          retries,
          reauth,
          wouldDo: signal.wouldDo.what,
        };
      const lost =
        signal?.kind === 'signed-out' ||
        (session !== undefined && (await session.atLogin().catch(() => false)));
      if (!lost) return failed(error, retries, reauth);
      if (retries > 0 || !(await signIn()))
        return { outcome: 'needs-human', retries, reauth };
    } finally {
      await session?.close().catch(() => undefined);
    }
  }
};

/** Marks the flow parked and hands the later task over, once: a parked flow isn't parked again. */
export const parkFlow = async (
  ports: Pick<EnginePorts<unknown>, 'store' | 'park' | 'clock'>,
  index: FlowIndex,
  version: number,
  reason: Parked['reason']
): Promise<Parked> => {
  if (index.parked !== undefined) return index.parked;
  const goal = currentVersion(index)?.definition.goal ?? '';
  const taskId = await ports
    .park({ flow: index.name, goal, version, reason })
    .catch(() => undefined);
  const at = isoText(ports.clock.now());
  const parked: Parked = {
    at,
    reason,
    ...(taskId === undefined ? {} : { taskId }),
  };
  await ports.store.writeIndex({ ...index, parked });
  await ports.store.append({
    kind: 'parked',
    flow: index.name,
    version,
    at,
    reason,
    ...(taskId === undefined ? {} : { taskId }),
  });
  return parked;
};

/** Runs a flow (its current version unless told) and logs the run. */
export const runFlowWith = async <P>(
  ports: EnginePorts<P>,
  { name, input = {}, dryRun = false, version: asked, testing }: RunInput
): Promise<RunResult> => {
  const index = await ports.store.index(name);
  if (index === undefined) throw new Error(`no flow named ${name}`);
  const version =
    asked === undefined ? currentVersion(index) : versionOf(index, asked);
  if (version === undefined)
    throw new Error(`${name} has no version ${asked ?? index.current}`);
  const problems = inputProblems(version.definition, input);
  if (problems.length > 0) throw new Error(problems.join('; '));

  const runId = ports.id();
  const startedAt = ports.clock.now();
  const ran = await attempt(ports, name, version, input, dryRun);
  const endedAt = ports.clock.now();
  const entry: RunEntry = {
    kind: 'run',
    flow: name,
    version: version.version,
    runId,
    startedAt: isoText(startedAt),
    endedAt: isoText(endedAt),
    durationMs: millisecondsBetween(startedAt, endedAt),
    outcome: ran.outcome,
    dryRun,
    retries: ran.retries,
    reauth: ran.reauth,
    cost: 0,
    ...(ran.error ?? {}),
    ...(ran.wouldDo === undefined ? {} : { wouldDo: ran.wouldDo }),
    ...(ran.missing === undefined ? {} : { missing: ran.missing }),
    ...(testing === undefined ? {} : { testing }),
  };
  await ports.store.append(entry);

  // A real run of the current version that worked unparks it; one only a
  // person can sign in again parks it.
  const current = version.version === index.current && testing === undefined;
  let parked = index.parked;
  if (current && ran.outcome === 'ok' && parked !== undefined) {
    const { parked: _was, ...rest } = index;
    await ports.store.writeIndex(rest);
    parked = undefined;
  }
  if (current && ran.outcome === 'needs-human')
    parked = await parkFlow(ports, index, version.version, 'human-sign-in');

  return {
    runId,
    flow: name,
    version: version.version,
    outcome: ran.outcome,
    ...(ran.output === undefined ? {} : { output: ran.output }),
    ...(ran.wouldDo === undefined ? {} : { wouldDo: ran.wouldDo }),
    ...(ran.error ?? {}),
    ...(ran.missing === undefined ? {} : { missing: ran.missing }),
    ...(parked === undefined ? {} : { parked }),
    ...(ran.outcome === 'failed' && testing === undefined
      ? { repair: { failingRunId: runId, from: version.version } }
      : {}),
  };
};
