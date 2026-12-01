/**
 * The agent's entrypoint: builds its real context and its behavior from the
 * environment it was started with (`behavior/context/startup.ts`). `cli.ts`
 * runs it, or calls one of its capabilities from outside the running process.
 * A configuration it can't start with ends the process with exit code 78.
 */
// Bun before 1.4.2 has no Temporal: drop the polyfill once the repo's Bun has it.
import 'temporal-polyfill/global';
import { rm } from 'node:fs/promises';
import { relative } from 'node:path';
import type { ModelRuntime } from '@earendil-works/pi-coding-agent';
import { inSubprocess } from '@macro-inc/muppet/core/code';
import type { Scripts } from '@macro-inc/muppet/runtimes/pieces';
import {
  type Checker,
  checker,
  loader,
} from '@macro-inc/muppet/utilities/scripts';
import { isoText } from '@macro-inc/muppet/utilities/time';
import { authorized } from './behavior/agent/authority.ts';
import {
  budgeted,
  capped,
  dailyRoom,
  fileLedger,
  recordSpend,
} from './behavior/agent/budget.ts';
import { processStops } from './behavior/agent/computer.ts';
import { guards } from './behavior/agent/guards/index.ts';
import { agentPi } from './behavior/agent/pi/index.ts';
import { profile } from './behavior/agent/profile.ts';
import { packagedSkills } from './behavior/agent/skills.ts';
import { capabilityServer } from './behavior/agent/wake.ts';
import { wakes } from './behavior/agent/wakes.ts';
import { browserPorts } from './behavior/capabilities/browser/context.ts';
import { conversationsSource } from './behavior/capabilities/chat/entry.ts';
import { restarter } from './behavior/capabilities/heartbeat/restart.ts';
import { childEnvironment, claude } from './behavior/context/children.ts';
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
  telemetryEnvironment,
  trace,
  traceparentVariable,
} from './behavior/context/telemetry.ts';
import { startToolHost } from './behavior/context/tool-host/index.ts';
import { transcripts } from './behavior/context/transcripts.ts';
import { type Assistant, assistant as makeAgent } from './behavior/index.ts';

const wakesLog = 'wakes';
const budgetOwner = 'budget';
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
/** The flag that makes `cli.ts exec` print its result for `inSubprocess` to read. */
export const resultFlag = '--result-line';

/** The value, or the process ends with the configuration exit code, saying what is wrong. */
const orExit = <Value>(configured: Configured<Value>): Value => {
  if (configured.kind === 'configured') return configured.value;
  console.error(`can't start: ${configured.message}`);
  return process.exit(exitCodes.configuration);
};

const started = orExit(startup(process.env, [capabilityServer]));
/** The stdio MCP servers every wake gets (the desktop server among them). */
export const mcpServers = started.mcpServers;
/** The argv prefix every child process runs under on a computer. */
export const childSandbox = started.sandbox;
const built = orExit(makeBase(started));

export const base = built.base;
export const wiring = built.wiring;

/** The files `cli.ts run` tells its launcher through: the last good HEAD, and the restart marker. */
export const launcherFiles = (): RunFiles => orExit(runFiles(process.env));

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

export { claude };

/** Bubblewrap, which the image provides when children run sandboxed. */
export const sandboxProgram = (): string | undefined => {
  const [program] = started.sandbox;
  if (program === undefined) return undefined;
  const found = Bun.which(program);
  if (found === null) throw new Error(`${program} is not on PATH`);
  return found;
};

// One type checker per process, made when first needed: in the agent's
// process by its first `describe` (signatures), and in each script's own
// `cli.ts exec` process by that script's check. It pays for loading
// TypeScript and reading the agent's code; a start needs neither. A failure
// to make it (a broken tsconfig) fails that call and is tried again by the
// next, so fixing the config needs no restart.
let made: Promise<Checker> | undefined;
const check = (): Promise<Checker> => {
  made ??= trace('agent.script_checker.build', async (span) => {
    try {
      const { default: typescript } = await import('typescript');
      const built = checker({ typescript, config: base.config.tsconfig });
      span.set('agent.script_checker.outcome', 'built');
      return built;
    } catch (error) {
      span.set('agent.script_checker.outcome', 'failed');
      throw error;
    }
  }).catch((error: unknown) => {
    made = undefined;
    throw error;
  });
  return made;
};

const load = loader({
  directory: base.config.scripts,
  script: { file: base.config.scriptType, name: 'Script' },
  // The type check of one script: with the checker's build, most of a
  // script's start, so it is a span of its own.
  check: (files) =>
    trace('agent.capability_script.check', async (span) => {
      const errors = (await check()).check(files);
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
    }),
  id: () => crypto.randomUUID(),
  write: async (path, text) => {
    await Bun.write(path, text);
  },
  remove: (path) => rm(path, { force: true }),
  load: (path) => import(path),
});

// A script the agent writes runs in a process of its own, with none of this
// one's environment or credentials: `cli.ts exec`, which type-checks it the
// same way, and reaches Macro through this process's relay. Each script that
// passes is written to the repository, so it can import its packages, under
// a fresh name, and only for as long as it takes to import it.
export const scripts: Scripts = {
  script: { file: base.config.scriptType, name: 'Script' },
  load,
  signatures: async (file, names) => (await check()).signatures(file, names),
  run: inSubprocess({
    timeoutMs: base.config.scriptTimeoutMs,
    run: (source, { timeoutMs, wakeId, invocationId }) =>
      trace('agent.capability_script', async (span) => {
        if (wakeId !== undefined) span.set('agent.wake_id', wakeId);
        const parent = span.traceparent();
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
              ...(wakeId === undefined ? {} : { [wakeVariable]: wakeId }),
              ...(invocationId === undefined
                ? {}
                : { [invocationVariable]: invocationId }),
              ...(parent === undefined
                ? {}
                : { [traceparentVariable]: parent }),
              ...telemetryEnvironment(process.env),
            },
            timeoutMs,
          }
        );
        span.set(
          'agent.script_outcome',
          ran.code === timedOut
            ? 'timed_out'
            : ran.code === 0
              ? 'exited'
              : 'failed'
        );
        return ran.code === timedOut
          ? { kind: 'timedOut', stdout: ran.stdout, stderr: ran.stderr }
          : { kind: 'exited', ...ran };
      }),
  }),
};

const ledger = fileLedger({
  disk: base.disk,
  join: base.join,
  directory: base.state.run(budgetOwner),
});
const spend = recordSpend({
  ledger,
  clock: base.clock,
  timeZone: base.config.timeZone,
});

/** Who drives the screen: desktop calls wait for the agent's turn, and their spans record it. */
const screen = browserPorts(base).driving;
/** The times a take-over froze this process, for the desktop calls it froze mid-way. */
const stops = processStops({ now: () => performance.now() });
setInterval(stops.tick, 1_000).unref();

/** Which wake ran for which event, so a handler can read back its own wake's receipts. */
const wakeIds = wakes();

// The tool host's commands and the desktop's MCP servers get the baseline, a
// way back into this agent with no key, and its git identity: nothing else
// of this process.
const toolEnvironment = async () =>
  childEnvironment(process.env, {
    ...(await wiring.relayed()),
    ...launcher,
    ...(await base.environment()),
  });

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
  return [...held, { name: 'relay', value: (await base.relay()).token }];
};

const sessionCopies = transcripts({
  live: sessionStore.file,
  committedDirectory: base.state.private(sessionsOwner),
  blobDirectory: base.state.log(blobsOwner),
  secrets: heldSecrets,
  join: base.join,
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
});

/** Pi's own directory, kept empty: wakes and side runs open their sessions there. */
const piDirectory = base.join(base.state.run(piOwner), piAgentDirectory);
const openPiSession = piSessions({
  runtime: models,
  agentDirectory: piDirectory,
  skills: [],
});

// Short runs with an area's own tools (the captcha fallback), on the same ledger.
const sideRun = sideRuns({
  roles: base.config.roles,
  openSession: openPiSession,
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

const piAgent = agentPi({
  roles: base.config.roles,
  // Wakes get the packaged skills; side runs only their area's own tools.
  openSession: piSessions({
    runtime: models,
    agentDirectory: piDirectory,
    skills: [packagedSkills],
  }),
  sessions: sessionStore,
  effects: wiring.effects,
  ended: async (run) => {
    const { kind, id } = run.session;
    await trace('agent.transcript.copy', async (span) => {
      span.set('agent.session.kind', kind);
      span.set('gen_ai.conversation.id', id);
      const copied = await sessionCopies.copy(kind, id);
      span.set('agent.transcript.entries', copied.entries);
      span.set('agent.transcript.redactions', copied.redactions);
    });
    const committed = sessionCopies.committed(kind, id);
    // A run that never opened its session has no transcript and no wake line.
    if (committed === undefined) return;
    // The wake's line and its session reach main with the next batch of commits.
    await (await assistant()).decorations.wakeDigest.ended({
      ...run,
      session: { kind, id, path: relative(base.config.root, committed) },
    });
  },
  toolHost: (environment) =>
    startToolHost({ sandbox: started.sandbox, environment }),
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
  started: wakeIds.started,
  trace,
  screenDriver: async () => (await screen.driver()).kind,
  // A reply's request lists its conversation's messages already.
  shownInRequest: [conversationsSource],
  processStopped: stops.stopped,
  record: async (entry) => {
    await base.log.event(wakesLog, entry);
    await spend(entry);
  },
});

// Every wake first decides who its owner is, then is held to the owner's daily
// cap, on a ledger that outlives restarts.
export const agent = authorized({
  agent: budgeted({
    agent: piAgent,
    ledger,
    caps: base.config.budget,
    clock: base.clock,
    timeZone: base.config.timeZone,
  }),
  authority: base.authority,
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
      sideRun,
      await ownCapabilities({
        root: base.config.root,
        join: base.join,
        disk: base.disk,
        load: (path) => import(path),
      }),
      restart,
      wakeIds
    ))();
  return assembled;
};
