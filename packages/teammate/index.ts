/**
 * The agent's entrypoint: builds its real context and its behavior from the
 * environment it was started with (`behavior/context/startup.ts`). `cli.ts`
 * runs it, or calls one of its capabilities from outside the running process.
 * A configuration it can't start with ends the process with exit code 78;
 * for `run`, after exporting an `agent.start.failed` span saying why.
 */
// Bun before 1.4.2 has no Temporal: drop the polyfill once the repo's Bun has it.
import 'temporal-polyfill/global';
import { rm } from 'node:fs/promises';
import { relative } from 'node:path';
import type { ModelRuntime } from '@earendil-works/pi-coding-agent';
import {
  inSubprocess,
  resultLine,
  typeErrors,
} from '@macro-inc/muppet/core/code';
import type { Scripts } from '@macro-inc/muppet/runtimes/pieces';
import {
  checker,
  loader,
  type RemoteChecker,
  scriptCheck,
  sourceHash,
} from '@macro-inc/muppet/utilities/scripts';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { authorized } from './behavior/agent/authority.ts';
import { finishWake } from './behavior/agent/billing.ts';
import {
  agentLedger,
  budgeted,
  budgetOwner,
  capped,
  dailyRoom,
  fileCreditsTold,
  recordSpend,
  type Sending,
} from './behavior/agent/budget.ts';
import { processStops } from './behavior/agent/computer.ts';
import { guards } from './behavior/agent/guards/index.ts';
import { mailEvent } from './behavior/agent/guards/mail-wake.ts';
import { homeSwitches } from './behavior/agent/home-switches.ts';
import { agentPi, type SessionKind } from './behavior/agent/pi/index.ts';
import { profile } from './behavior/agent/profile.ts';
import { readRestored } from './behavior/agent/restored.ts';
import { scriptChecker } from './behavior/agent/script-checker.ts';
import { packagedSkills } from './behavior/agent/skills.ts';
import { wakeIdAttribute } from './behavior/agent/wake.ts';
import { wakes } from './behavior/agent/wakes.ts';
import { accountManagerSecrets } from './behavior/capabilities/account-manager/context.ts';
import { browserPorts } from './behavior/capabilities/browser/context.ts';
import { receiptsDirectoryOf } from './behavior/capabilities/chat/context.ts';
import {
  conversationChannel,
  conversationsSource,
} from './behavior/capabilities/chat/entry.ts';
import { receipts } from './behavior/capabilities/chat/receipts.ts';
import { restarter } from './behavior/capabilities/heartbeat/restart.ts';
import { isHelloScript } from './behavior/capabilities/identity/prompt.ts';
import { screenPorts } from './behavior/capabilities/screen/context.ts';
import { wakeStatus } from './behavior/capabilities/status/context.ts';
import { importedNames } from './behavior/capabilities/status/signals.ts';
import { steerPorts } from './behavior/capabilities/steer/context.ts';
import { diagnosisEvent } from './behavior/capabilities/telemetry/diagnosis.ts';
import {
  scriptFailure,
  scriptSpan,
} from './behavior/capabilities/telemetry/failures.ts';
import {
  childEnvironment,
  nativeLibraryPath,
  nativeLibraryPathVariable,
} from './behavior/context/children.ts';
import { failure, harnessTimeoutMs } from './behavior/context/harness.ts';
import { base as makeBase } from './behavior/context/index.ts';
import { mcpTools } from './behavior/context/mcp-tools.ts';
import { ownCapabilities } from './behavior/context/own.ts';
import { piSessions, relayedRuntime } from './behavior/context/pi.ts';
import { sessionFiles } from './behavior/context/sessions.ts';
import { timedOut } from './behavior/context/shell.ts';
import { sideCalls, sideRuns } from './behavior/context/side.ts';
import {
  type Configured,
  exitCodes,
  type RunFiles,
  runFiles,
  startup,
} from './behavior/context/startup.ts';
import {
  reportFailedStart,
  telemetryEnvironment,
  trace,
  traceparentVariable,
  unconfiguredAgentId,
} from './behavior/context/telemetry.ts';
import { startToolHost } from './behavior/context/tool-host/index.ts';
import { transcripts } from './behavior/context/transcripts.ts';
import { type Assistant, assistant as makeAgent } from './behavior/index.ts';

const wakesLog = 'wakes';
/** Pi's sessions, live (`state/run/sessions/<kind>/<id>.jsonl`), and Pi's own directory, kept empty. */
const sessionsOwner = 'sessions';
const piOwner = 'pi';
const blobsOwner = 'blobs';
const piAgentDirectory = 'agent';
/** Where a script's process finds the wake it runs in (the secrets capability's session id). */
const wakeVariable = 'MUPPET_WAKE_ID';
/** And the tool call that runs it, which its side effects are recorded under. */
const invocationVariable = 'MUPPET_INVOCATION_ID';
const restartVariable = 'MUPPET_RESTART_FILE';
/**
 * The `sourceHash` of the script on a script process's stdin, when the
 * agent's process has checked it already: that exact script runs unchecked.
 */
export const checkedVariable = 'MUPPET_SCRIPT_CHECKED';
/** The flag that makes `cli.ts exec` print its result for `inSubprocess` to read. */
export const resultFlag = '--result-line';

const runsTheAgent = process.argv[2] === 'run';

/**
 * The value, or the process ends with the configuration exit code, saying
 * what is wrong: on stderr, and, for `run`, in one exported
 * `agent.start.failed` span, since its start's own telemetry hasn't begun
 * (for `launcherFiles` it has, so the span carries the agent's own id).
 */
const orExit = async <Value>(configured: Configured<Value>): Promise<Value> => {
  if (configured.kind === 'configured') return configured.value;
  console.error(`can't start: ${configured.message}`);
  if (runsTheAgent)
    await reportFailedStart({
      environment: process.env,
      agentId: unconfiguredAgentId,
      message: configured.message,
      wait: (ms) => Bun.sleep(ms),
    });
  return process.exit(exitCodes.configuration);
};

const started = await orExit(startup(process.env));
/** The stdio MCP servers every wake gets (the desktop server among them). */
export const mcpServers = started.mcpServers;
/** The argv prefix every child process runs under on a computer. */
export const childSandbox = started.sandbox;
const built = await orExit(makeBase(started));

export const base = built.base;
export const wiring = built.wiring;

// The owner's day (`config.timeZone`) is Macro's answer as the agent starts;
// scripts read the one the agent's process last learned.
if (runsTheAgent) await wiring.ownerTimeZone.learn();

// A key a newer template added, or a typo: ignored, and said once per start.
if (runsTheAgent && base.config.unknownSettings.length > 0)
  console.warn(
    JSON.stringify({
      event: 'teammate.settings.unknown_keys',
      keys: base.config.unknownSettings,
    })
  );

/** The files `cli.ts run` tells its launcher through: the last good HEAD, and the restart marker. */
export const launcherFiles = (): Promise<RunFiles> =>
  orExit(runFiles(process.env));

// A land can happen in any of the agent's processes (a script, `bin/agent`),
// so asking for a restart only touches the supervisor's marker, whose path
// unit restarts the service; no process exits on its own. The path is passed
// on to every child, and is no secret.
const restartFile = process.env[restartVariable];
const launcher: Readonly<Record<string, string>> =
  restartFile === undefined ? {} : { [restartVariable]: restartFile };
const restart =
  restartFile === undefined
    ? undefined
    : restarter({
        disk: base.disk,
        file: restartFile,
        clock: base.clock,
        exit: () => undefined,
      });

/** Bubblewrap, which the image provides when children run sandboxed. */
export const sandboxProgram = (): string | undefined => {
  const [program] = started.sandbox;
  if (program === undefined) return undefined;
  const found = Bun.which(program);
  if (found === null) throw new Error(`${program} is not on PATH`);
  return found;
};

// One type checker per process, made when first needed. In the agent's
// process it is on a thread of its own (`checkScriptsOnThread`), built and
// warmed once the agent has reported online, and kept for the process's
// life: a check never holds up chat or the heartbeat. A CLI command
// (`exec`, `describe`, a function) checks on its main thread instead: it
// has nothing else to do, and must end when its work does, which a Bun
// worker thread prevents. The build reads TypeScript and the agent's code;
// a start needs neither. A failure to make it (a broken tsconfig), or its
// thread ending or being stopped, fails that call, and the next makes
// another, so fixing the config needs no restart.
let onThread = false;

/** Makes this process's script checks on a thread of their own: for the agent's process, which lives long. */
export const checkScriptsOnThread = (): void => {
  onThread = true;
};

/** A checker being made, or made; `stop` ends it at once, made or not. */
type Building = {
  readonly checker: Promise<RemoteChecker>;
  readonly stop: () => Promise<void>;
};
let current: Building | undefined;

const here = async (): Promise<RemoteChecker> => {
  const { default: typescript } = await import('typescript');
  const built = checker({ typescript, config: base.config.tsconfig });
  return {
    check: async (files) => built.check(files),
    signatures: async (file, names) => built.signatures(file, names),
  };
};

/** This process's checker: the one being made or made, or a new one. */
const check = (): Building => {
  if (current !== undefined) return current;
  const forget = () => {
    if (current === building) current = undefined;
  };
  // The thread starts now, so it can be stopped before it is ready.
  const thread = onThread
    ? scriptChecker({ config: base.config.tsconfig, died: forget })
    : undefined;
  const made = trace('agent.script_checker.build', async (span) => {
    span.set('agent.script_checker.thread', onThread);
    try {
      const built =
        thread === undefined
          ? await here()
          : await thread.ready.then(() => thread);
      span.set('agent.script_checker.outcome', 'built');
      return built;
    } catch (error) {
      span.set('agent.script_checker.outcome', 'failed');
      await thread?.stop();
      throw error;
    }
  });
  const building: Building = {
    checker: made,
    stop: async () => {
      forget();
      await thread?.stop();
    },
  };
  current = building;
  made.catch(forget);
  return building;
};

const script = { file: base.config.scriptType, name: 'Script' };

// The type check of one script: with the checker's build, most of a
// script's start, so it is a span of its own. With `building`, by that
// checker, so whoever gives up on the check stops the one that had it.
const checkFiles = (
  files: Readonly<Record<string, string>>,
  building: Building = check()
) =>
  trace('agent.capability_script.check', async (span) => {
    const errors = await (await building.checker).check(files);
    span.set(
      'agent.script_check.outcome',
      errors === undefined ? 'passed' : 'type_errors'
    );
    if (errors !== undefined)
      span.set(
        'agent.script_check.errors',
        errors.match(/error TS\d+/g)?.length ?? 0
      );
    return errors;
  });

/** Loads a script, checking it unless it is the one whose hash is `checked`. */
export const loadScript = (checked?: string) =>
  loader({
    directory: base.config.scripts,
    script,
    check: (files) => checkFiles(files),
    id: () => crypto.randomUUID(),
    ...(checked === undefined ? {} : { checked }),
    write: async (path, text) => {
      await Bun.write(path, text);
    },
    remove: (path) => rm(path, { force: true }),
    load: (path) => import(path),
  });

/** Checks a script as its process would, by `building`. */
const checkScript = (source: string, building: Building = check()) =>
  scriptCheck({
    directory: base.config.scripts,
    script,
    check: (files) => checkFiles(files, building),
    id: () => crypto.randomUUID(),
  })(source);

let warming: Promise<void> | undefined;

/**
 * Builds this process's checker and reads the agent's code into it, by
 * checking a script that does nothing: so the agent's first script is
 * checked warm. Once per process: a second call is the first's. Never
 * fails; the first real check would say what is wrong.
 */
export const warmScripts = (): Promise<void> => {
  warming ??= trace('agent.script_checker.warm', async () => {
    await checkScript('export const main = () => undefined;');
  }).catch(() => undefined);
  return warming;
};

/**
 * The longest the agent's process gives a script's check, out of the
 * script's own time. One that takes longer (a type that never stops
 * expanding, a thread that never starts) would hold up every check after
 * it: that checker is stopped, the next check makes another, and the
 * script's own process checks it, in the time left.
 */
const checkDeadlineMs = 60_000;

/** A script checked here, or not, if this process can't check (its own process then does). */
type Precheck =
  | { readonly kind: 'checked'; readonly errors: string | undefined }
  | { readonly kind: 'unchecked'; readonly why: 'deadline' | 'error' };
const precheck = async (
  source: string,
  deadlineMs: number
): Promise<Precheck> => {
  const building = check();
  const late = Promise.withResolvers<Precheck>();
  const deadline = setTimeout(
    () => late.resolve({ kind: 'unchecked', why: 'deadline' }),
    deadlineMs
  );
  try {
    const checked = await Promise.race([
      checkScript(source, building).then(
        (errors): Precheck => ({ kind: 'checked', errors })
      ),
      late.promise,
    ]);
    if (checked.kind === 'unchecked') await building.stop();
    return checked;
  } catch {
    return { kind: 'unchecked', why: 'error' };
  } finally {
    clearTimeout(deadline);
  }
};

// A script the agent writes runs in a process of its own, with none of this
// one's environment or credentials: `cli.ts exec`, which reaches Macro
// through this process's relay. This process checks it first, with its warm
// checker: one that doesn't type-check never starts a process, and one that
// does runs there unchecked, if it is the very text checked (its hash goes
// along). If this process can't check, the script's own process does. Each
// script is written to the repository, so it can import its packages, under
// a fresh name, and only for as long as it takes to import it.
/** The span attribute naming the functions a script imports. */
const scriptImportsAttribute = 'agent.script_imports';

/** How a script's process ended, as its span says. */
const outcomeOf = (code: number): 'timed_out' | 'exited' | 'failed' => {
  if (code === timedOut) return 'timed_out';
  return code === 0 ? 'exited' : 'failed';
};

export const scripts: Scripts = {
  script,
  load: loadScript(),
  signatures: async (file, names) =>
    (await check().checker).signatures(file, names),
  run: (source, options = {}) =>
    trace(scriptSpan, async (span) => {
      if (options.wakeId !== undefined)
        span.set(wakeIdAttribute, options.wakeId);
      // The functions it imports, by name only: the script's own process takes
      // its spans with it when its time limit kills it, so this span is all a
      // hung script leaves to say what it was waiting on.
      span.set(
        scriptImportsAttribute,
        importedNames(source).slice(0, 20).join(',')
      );
      // Whether the script's process was stopped at its time limit.
      let stopped = false;
      const executed = await inSubprocess({
        timeoutMs: base.config.scriptTimeoutMs,
        run: async (source, { timeoutMs, wakeId, invocationId }) => {
          // One deadline for the check and the run: the run gets what the
          // check left.
          const startedAt = performance.now();
          // A new agent's hello is checked already (`isHelloScript`): its
          // first wake never waits on a cold checker.
          const hello = isHelloScript(source);
          if (hello) {
            span.set('agent.script_check.prechecked', 'hello');
            span.set(
              'agent.intro.since_start_ms',
              Math.round(process.uptime() * 1000)
            );
          }
          const checked: Precheck = hello
            ? { kind: 'checked', errors: undefined }
            : await precheck(source, Math.min(checkDeadlineMs, timeoutMs));
          // Why this process didn't check it, so its own process checks it cold.
          if (checked.kind === 'unchecked')
            span.set('agent.script_check.skipped', checked.why);
          const left = Math.round(timeoutMs - (performance.now() - startedAt));
          if (left <= 0) {
            stopped = true;
            span.set('agent.script_outcome', 'timed_out');
            return { kind: 'timedOut', stdout: '', stderr: '' };
          }
          // One that doesn't type-check never starts a process: the same
          // result its process would have given.
          if (checked.kind === 'checked' && checked.errors !== undefined) {
            span.set('agent.script_outcome', 'failed');
            return {
              kind: 'exited',
              code: 1,
              stdout: resultLine(typeErrors(checked.errors)),
              stderr: '',
            };
          }
          const parent = span.traceparent();
          const nativeLib = nativeLibraryPath(process.env);
          const ran = await base.shell.run(
            [
              ...started.sandbox,
              process.execPath,
              base.config.cli,
              'exec',
              resultFlag,
              '-',
            ],
            {
              cwd: base.config.root,
              stdin: source,
              env: {
                ...(await wiring.relayed()),
                ...launcher,
                ...(nativeLib === undefined
                  ? {}
                  : { [nativeLibraryPathVariable]: nativeLib }),
                ...(wakeId === undefined ? {} : { [wakeVariable]: wakeId }),
                ...(invocationId === undefined
                  ? {}
                  : { [invocationVariable]: invocationId }),
                ...(parent === undefined
                  ? {}
                  : { [traceparentVariable]: parent }),
                ...(checked.kind === 'checked'
                  ? { [checkedVariable]: sourceHash(source) }
                  : {}),
                ...telemetryEnvironment(process.env),
              },
              timeoutMs: left,
            }
          );
          stopped = ran.code === timedOut;
          span.set('agent.script_outcome', outcomeOf(ran.code));
          return stopped
            ? { kind: 'timedOut', stdout: ran.stdout, stderr: ran.stderr }
            : { kind: 'exited', ...ran };
        },
      })(source, options);
      // Why it failed, as a class, and the span failed with it: what the
      // ring takes for a failure (`capabilities/telemetry/failures.ts`).
      const failure = scriptFailure(executed, stopped);
      if (failure !== undefined) {
        span.set('agent.script_failure', failure);
        span.fail?.(failure);
      }
      return executed;
    }),
};

const ledger = agentLedger(base);
const spend = recordSpend({
  ledger,
  clock: base.clock,
  timeZone: base.config.timeZone,
});

/** Who drives the screen: desktop calls wait for the agent's turn, and their spans record it. */
const screen = browserPorts(base).driving;
/** The times this process was stopped, for the desktop calls a stop caught mid-way. */
const stops = processStops({ now: () => performance.now() });
setInterval(stops.tick, 1_000).unref();

/** Which wake ran for which event, so a handler can read back its own wake's receipts. */
const wakeIds = wakes();
/** Marks each reply run before it runs, so its scripts answer its conversation once. */
const replyRuns = receipts({
  disk: base.disk,
  join: base.join,
  directory: receiptsDirectoryOf(base.state, base.join),
  clock: base.clock,
  wakeId: undefined,
  id: () => crypto.randomUUID(),
});

// The tool host's commands and the desktop's MCP servers get the baseline, a
// way back into this agent with no key, its git identity and where spans go:
// nothing else of this process.
const toolEnvironment = async () => {
  const nativeLib = nativeLibraryPath(process.env);
  return childEnvironment(process.env, {
    ...(await wiring.relayed()),
    ...launcher,
    ...(nativeLib === undefined
      ? {}
      : { [nativeLibraryPathVariable]: nativeLib }),
    ...(await base.environment()),
    // Where spans go, so a `bin/agent` the shell runs exports its own.
    ...telemetryEnvironment(process.env),
  });
};

const sessionStore = sessionFiles({
  directory: base.state.run(sessionsOwner),
  cwd: base.config.root,
  join: base.join,
  now: () => isoText(base.clock.now()),
});

/** Every secret this process holds, by name, so no transcript keeps one. */
const heldSecrets = async () => {
  const names = await base.credentials.names();
  const held = await Promise.all(
    names.map(async (name) => ({
      name,
      value: await base.credentials.get(name),
    }))
  );
  const managed = await accountManagerSecrets(base);
  return [
    ...held,
    ...managed,
    { name: 'relay', value: (await base.relay()).token },
  ];
};

const sessionCopies = transcripts({
  live: sessionStore.file,
  committedDirectory: base.state.private(sessionsOwner),
  blobDirectory: base.state.log(blobsOwner),
  secrets: heldSecrets,
  join: base.join,
});

/** Copies a session's new entries, scrubbed, to its committed copy, in its own span. */
const copyTranscript = (kind: SessionKind, id: string) =>
  trace('agent.transcript.copy', async (span) => {
    span.set('agent.session.kind', kind);
    span.set('gen_ai.conversation.id', id);
    const copied = await sessionCopies.copy(kind, id);
    span.set('agent.transcript.entries', copied.entries);
    span.set('agent.transcript.redactions', copied.redactions);
    return copied;
  });

// One model runtime for wakes and side questions, made when first needed.
let modelRuntime: Promise<ModelRuntime> | undefined;
const models = (): Promise<ModelRuntime> => {
  modelRuntime ??= base.relay().then(relayedRuntime);
  return modelRuntime;
};

const side = sideCalls({
  roles: base.config.roles,
  runtime: models,
  spend,
  trace,
  now: () => base.clock.now().epochMilliseconds,
  scriptWakeId: started.invocation?.wakeId,
});

/** Pi's own directory, kept empty: wakes, calls and side runs open their sessions there. */
const piDirectory = base.join(base.state.run(piOwner), piAgentDirectory);
// Every session's `<current_time>`: the owner's zone as Macro answers it.
const time = {
  now: () => base.clock.now(),
  ownerZone: wiring.ownerTimeZone.current,
};
// Wakes and calls get the packaged skills; side runs only their area's own tools.
const openSession = piSessions({
  runtime: models,
  agentDirectory: piDirectory,
  skills: [packagedSkills],
  time: { ...time, askOwner: true },
});

const toolHost = (environment: Readonly<Record<string, string>>) =>
  startToolHost({ sandbox: started.sandbox, environment });

// Short runs with an area's own tools (the captcha fallback), on the same ledger.
const sideRun = sideRuns({
  roles: base.config.roles,
  openSession: piSessions({
    runtime: models,
    agentDirectory: piDirectory,
    skills: [],
    time: { ...time, askOwner: false },
  }),
  spend,
  room: dailyRoom({
    ledger,
    caps: base.config.budget,
    clock: base.clock,
    timeZone: base.config.timeZone,
  }),
  catalog: async ({ provider, id }) => {
    const found = (await models()).getModel(provider, id);
    return found === undefined
      ? undefined
      : { api: found.api, cost: found.cost };
  },
  cwd: piDirectory,
});

/** The harness's teammate routes, through the agent's own relay. */
const harness = {
  relay: base.relay,
  fetch: (request: Request) => fetch(request),
  trace,
  timeoutMs: harnessTimeoutMs,
};

/** Notes for running wakes, and which wakes are running: the steer area's, on the same disk. */
export const steer = steerPorts(base);

/** The teammate's Home Manager switches since the last wake, as spans (`behavior/agent/home-switches.ts`). */
const reportHomeSwitches = homeSwitches({
  disk: base.disk,
  trace,
  log: base.join(
    base.config.home,
    '.local',
    'state',
    'macro-home',
    'activations.jsonl'
  ),
});

const piAgent = agentPi({
  roles: base.config.roles,
  openSession,
  sessions: sessionStore,
  effects: wiring.effects,
  ended: async (run) => {
    // Inside the wake's span: a switch it ran is its child. Never fails the wake.
    await reportHomeSwitches().catch((error: unknown) =>
      base.log.event('home', {
        reported: 'failed',
        error: error instanceof Error ? error.name : 'unknown',
      })
    );
    const { kind, id } = run.session;
    await copyTranscript(kind, id);
    const committed = sessionCopies.committed(kind, id);
    // A run that never opened its session has no transcript and no wake line.
    if (committed === undefined) return;
    // The wake's line and its session reach main with the next batch of commits.
    await (await assistant()).decorations.wakeDigest.ended({
      ...run,
      session: { kind, id, path: relative(base.config.root, committed) },
    });
  },
  toolHost,
  extraTools: mcpTools({
    servers: started.mcpServers,
    sandbox: started.sandbox,
    environment: toolEnvironment,
  }),
  profile: capped(profile(base.config), base.config.budget.perRunUsd),
  environment: toolEnvironment,
  after: (milliseconds, run) => {
    const timer = setTimeout(run, milliseconds);
    return () => clearTimeout(timer);
  },
  clock: base.clock,
  guards,
  wakeId: () => Bun.randomUUIDv7(),
  started: async (event, id) => {
    wakeIds.started(event, id);
    wiring.wakeStarted(id);
    const channelId = conversationChannel(event);
    if (channelId !== undefined) await replyRuns.replying(id, channelId);
  },
  wakeOver: wiring.wakeEnded,
  billing: {
    finish: async (wakeId) => {
      const finished = await finishWake(harness, wakeId);
      // A wake the harness never heard finish still ends when it goes idle.
      if (finished.outcome !== 'finished' && finished.outcome !== 'unknown')
        await base.log.event(wakesLog, {
          wake_finish: wakeId,
          ...failure(finished),
        });
    },
  },
  trace,
  screenDriver: async () => (await screen.driver()).kind,
  // A desktop call a take-over refused: the hand-back wakes the agent to carry on.
  ownerRefused: async () => {
    const current = await screen.driver();
    if (current.kind === 'owner' && current.driveId !== undefined)
      await screenPorts(base).interrupt(current.driveId);
  },
  // A reply's request lists its conversation's messages already, and a
  // diagnosis's request names its failure's fields.
  // A mail wake's request shows its id and risk; its link keys are for the guard alone.
  shownInRequest: [conversationsSource, diagnosisEvent, mailEvent],
  processStopped: stops.stopped,
  notes: async (wakeId) => (await steer.deliver(wakeId, 'hook'))?.text,
  // A job's wake can be called off (`cancelJob`): it registers its stop, then
  // checks whether its job was called off before that.
  stops: steer.stops,
  calledOff: async ({ request }) => {
    const job = await steer.running.expected(request);
    if (job === undefined) return false;
    const digest = await (await assistant()).decorations.jobs.read(job.taskId);
    return digest?.cancel !== undefined;
  },
  running: {
    started: async ({ event, request }, wakeId) => {
      // A job's run: the runner filed the job under the request it asks.
      const job = await steer.running.expected(request);
      await steer.running.started({
        wakeId,
        event: event.name,
        startedAt: isoText(base.clock.now()),
        ...(job === undefined ? {} : { job }),
      });
    },
    // A job's notes outlive its wake: the job's next run reads them, or its end answers them.
    ended: (wakeId) => steer.running.ended(wakeId),
  },
  status: wakeStatus(base),
  record: async (entry) => {
    await base.log.event(wakesLog, entry);
    await spend(entry);
  },
});

// Every wake first decides who its owner is, then is held to the owner's daily
// cap, on a ledger that outlives restarts. A wake that ends with its payer
// out of AI credits is a pause: the owner hears it once a day.
export const agent = authorized({
  agent: budgeted({
    agent: piAgent,
    ledger,
    caps: base.config.budget,
    clock: base.clock,
    timeZone: base.config.timeZone,
    credits: fileCreditsTold({
      disk: base.disk,
      join: base.join,
      directory: base.state.run(budgetOwner),
    }),
    owner: {
      tell: (text) =>
        sendWithin(ownerLineTimeoutMs, async () => {
          const client = await base.macro();
          const channel = await client.channels.dm(
            client.users.byId(base.config.owner)
          );
          await channel.send(text);
        }),
      log: (entry) => base.log.event(wakesLog, entry),
      trace,
    },
  }),
  authority: base.authority,
});

/** How long a wake waits for its line to the owner to send before going on. */
const ownerLineTimeoutMs = 10_000;

/** `send`, waited on for at most `ms`: sent, failed, or out of time. */
const sendWithin = (ms: number, send: () => Promise<void>): Promise<Sending> =>
  new Promise((resolve) => {
    const timer = setTimeout(() => resolve({ outcome: 'timed_out' }), ms);
    send().then(
      () => {
        clearTimeout(timer);
        resolve({ outcome: 'sent' });
      },
      (error: unknown) => {
        clearTimeout(timer);
        resolve({
          outcome: 'failed',
          error: error instanceof Error ? error.name : 'unknown',
        });
      }
    );
  });

let assembled: Promise<Assistant> | undefined;

/**
 * The behavior, with the agent's own capabilities, built once per process
 * and only by a command that needs it: `guard` never loads the agent's own
 * code, so a broken capability can't weaken the guards. Its side questions
 * (people's appraisals, a call's judge) go to the gateways a wake uses, on
 * the same ledger.
 */
export const assistant = (): Promise<Assistant> => {
  assembled ??= (async () =>
    makeAgent(
      base,
      agent,
      side,
      // A call's brain is a Pi session in its own session file, on the same
      // runtime and tool host as a wake, and its transcript is kept as one's is.
      {
        openSession,
        sessions: sessionStore,
        toolHost,
        transcripts: { copy: copyTranscript },
        wakeId: () => Bun.randomUUIDv7(),
      },
      sideRun,
      await ownCapabilities({
        root: base.config.root,
        join: base.join,
        disk: base.disk,
        load: (path) => import(path),
      }),
      restart,
      wakeIds,
      // So the Macro computer it runs on is awake for its schedules.
      async (at) =>
        (await base.macro()).me.setNextScheduledWake(
          at === null ? undefined : new Date(at)
        ),
      (after) => readRestored(harness, after),
      steer
    ))();
  return assembled;
};
