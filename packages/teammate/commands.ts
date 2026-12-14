/**
 * bin/agent's commands that run as the agent (see `cli.ts`).
 *
 *   bin/agent run                     run the agent: listen for events until stopped
 *   bin/agent list                    its catalog, one line per capability
 *   bin/agent describe <name>...      full docs of capabilities, or of single functions
 *   bin/agent <function> [json|-]     call a function of a capability; its output is printed as JSON
 *   bin/agent exec <file|->           type-check and run a code-mode script, as RunCapabilityScript does
 *
 * A function called here runs in its own process, with the same context and
 * state as the running agent, so anything it can do in a wake, or a
 * person can do from a shell. It is called by a one-line script, so its JSON
 * input is type-checked like any script's: a mistyped flag, or input the
 * function doesn't take, is refused before anything runs.
 *
 * Everything it needs is in its environment (`behavior/context/startup.ts`);
 * without it, it exits 78. `run` exits 0 when stopped. `cli.ts` loads this
 * module for every command but `eval`, which needs none of that environment.
 */
// Bun before 1.4.2 has no Temporal: drop the polyfill once the repo's Bun has it.
import { createInterface } from 'node:readline';
import { Telemetry } from '@macro-inc/observability/core';
import {
  exitFlushLimitMs,
  startTelemetry,
  trace,
  traceparentVariable,
  traceStart,
  underParent,
} from './behavior/context/telemetry.ts';
import 'temporal-polyfill/global';
import {
  describe,
  moduleOf,
  summarize,
} from '@macro-inc/muppet/core/capability';
import {
  calling,
  type Executed,
  execute,
  resultLine,
} from '@macro-inc/muppet/core/code';
import { describeError } from '@macro-inc/muppet/core/error';
import { parallel } from '@macro-inc/muppet/runtimes/parallel';
import { sourceHash } from '@macro-inc/muppet/utilities/scripts';
import { checkDesktop } from './behavior/agent/desktop-doctor.ts';
import {
  WorkerRequest,
  workerCommand,
  workerNonceVariable,
  workerReadyMarker,
  workerReplyLine,
} from './behavior/agent/script-runner.ts';
import { inWake } from './behavior/agent/wakes.ts';
import {
  onlineRoute,
  reportsOnline,
} from './behavior/capabilities/chat/online.ts';
import { stayOnline } from './behavior/capabilities/chat/presence.ts';
import { armRestartIfPending } from './behavior/capabilities/heartbeat/live.ts';
import {
  gitCommand,
  gitTrustOf,
} from './behavior/capabilities/heartbeat/repository.ts';
import {
  answersHealth,
  markHealthy,
} from './behavior/capabilities/heartbeat/restart.ts';
import { ensureSchedules } from './behavior/capabilities/heartbeat/schedules.ts';
import { readPrinciples } from './behavior/capabilities/identity/principles.ts';
import { resetSteer } from './behavior/capabilities/steer/context.ts';
import {
  relayedEffects,
  unrecorded,
  withEffects,
} from './behavior/context/effects.ts';
import { macroKey } from './behavior/context/index.ts';
import { reportRuntimeReady } from './behavior/context/runtime-maintenance.ts';
import {
  configured,
  exitCodes,
  startOrExit,
} from './behavior/context/startup.ts';
import { ensureIntroduction } from './behavior/events/handlers/identity.ts';
import { charter } from './behavior/prompt/charter.ts';
import { maskSecrets, maskSecretsInJson } from './behavior/redaction/index.ts';
import {
  base,
  assistant as built,
  checkedVariable,
  checkScriptsOnThread,
  invocationVariable,
  launcherFiles,
  loadScript,
  mcpServers,
  resultFlag,
  scripts,
  steer,
  stopScripts,
  wakeVariable,
  warmScripts,
  wiring,
} from './index.ts';

// Imports are evaluated before this line runs: loading the code ends here.
const loadedAt = Date.now();

const usage = 'usage: bin/agent <run|list|describe|exec|function> [input]';
const presenceLog = 'presence';
const openState = 1;

const [command, ...rest] = process.argv.slice(2);

/** An argument, or all of stdin when it is `-`. Never stdin unasked: a hook or a script leaves it open, and the read would wait forever. */
const input = async (argument: string | undefined): Promise<string> =>
  argument === '-' ? await Bun.stdin.text() : (argument ?? '');

const print = (value: unknown): void => {
  console.log(
    typeof value === 'string' ? value : JSON.stringify(value, null, 2)
  );
};

/**
 * What a script or a function returned, printed for whoever ran `bin/agent`
 * (the agent's own shell, often) with the secrets in it masked.
 */
const printMasked = (value: unknown): void => {
  // Nothing returned prints as it always has, not as JSON's null.
  if (value === undefined) print(value);
  else if (typeof value === 'string') print(maskSecrets(value).value);
  else print(maskSecretsInJson(value).value);
};

const fail = (message: string): never => {
  console.error(message);
  process.exit(1);
};

/**
 * Exports this process's spans before it exits, waiting at most
 * `exitFlushLimitMs`: within `stopGraceMs` of a SIGTERM, and an unreachable
 * collector never holds a command up for long.
 */
const flushBeforeExit = (): Promise<void> =>
  Promise.race([Telemetry.flush(), Bun.sleep(exitFlushLimitMs)]);

/** Why a script's process is ending before its script returned. */
type Interruption =
  | { readonly kind: 'stopped' }
  | {
      readonly kind: 'unhandled_rejection' | 'uncaught_exception';
      readonly error: unknown;
    };

/** What a script that was interrupted gave: a failure, saying why. */
const interruptedScript = (interruption: Interruption): Executed =>
  interruption.kind === 'stopped'
    ? {
        kind: 'failed',
        error: 'the script was stopped at its time limit',
        logs: '',
      }
    : {
        kind: 'failed',
        error: `an error nothing caught (often a promise not awaited) ended the script's process: ${describeError(interruption.error)}`,
        logs: '',
        reason: 'threw',
      };

const run = async (): Promise<void> => {
  // This process lives long: its script checks go on a thread of their own.
  checkScriptsOnThread();
  // Everything the agent needs to run is checked before anything starts,
  // including the files it tells its launcher through (`launcherFiles`): a
  // healthy boot, or a restart onto code it landed.
  const files = await launcherFiles();
  // Wakes are traces of their own: the event loop starts in this context,
  // outside the start's span.
  const outsideStart = Telemetry.captureContext();
  // The script checker, built and warmed on its own thread in a trace of
  // its own, so the first wake's first script (a new agent's hello) is
  // checked warm. It starts once the online report is answered, so it
  // never takes the computer's few CPUs from that report (the rest of the
  // start and the first wake overlap it); after a healthy boot if presence
  // never opened. Nothing waits for it.
  const warm = () => void outsideStart.run(() => warmScripts());
  const { running } = await startOrExit(
    () =>
      traceStart(
        process.env,
        async (phase) => {
          // The online report comes later, when presence opens; it still
          // belongs to the start, so Macro's side joins the setup trace.
          const startContext = Telemetry.captureContext();
          // The desktop server's readiness, beside the start rather than in
          // its way: its own span under the start's trace, never failing it.
          void startContext.run(async () => {
            try {
              await Telemetry.span('agent.start.desktop', async (span) => {
                const found = await checkDesktop({
                  servers: mcpServers,
                  shell: base.shell,
                  sleep: (milliseconds) => Bun.sleep(milliseconds),
                });
                for (const [name, value] of Object.entries(found))
                  span.setAttr(name, value);
              });
            } catch {
              // checkDesktop never throws; a failure of telemetry itself never fails the start.
            }
          });
          // The package's behavior and the agent's own capabilities: one
          // that won't load fails the boot here, in the start's trace.
          const assistant = await phase('agent.start.capabilities', () =>
            built()
          );
          const { presence, hosts } = await phase('agent.start.addresses', () =>
            configured(wiring.addresses)
          );
          const apiKey = await phase('agent.start.credentials', () =>
            configured(() => base.credentials.get(macroKey))
          );
          process.on('SIGTERM', () => {
            // An orderly stop is on record first, so the next boot is a
            // restart, not a crash, and work it cuts off is told apart.
            // The status line says idle too, a few seconds at most, so a
            // "working" line doesn't outlive the process.
            void Promise.all([
              assistant.decorations.boot.stopping().catch(() => undefined),
              assistant.decorations.status.stopping().catch(() => undefined),
              stopScripts().catch(() => undefined),
            ])
              .then(() => Telemetry.flush())
              .finally(() => process.exit(exitCodes.stopped));
          });
          // Once presence is open, the agent tells Macro it is up: its row turns
          // Running and its inviter hears it is ready.
          const online = reportsOnline({
            post: () =>
              startContext.run(async () => {
                const status = await Telemetry.span(
                  'agent.online.report',
                  { kind: 'client' },
                  async (span) => {
                    const headers: Record<string, string> = {
                      'x-macro-user-api-key': apiKey,
                    };
                    span.injectTraceHeaders(headers);
                    const { status } = await fetch(
                      `${hosts.auth}${onlineRoute}`,
                      { method: 'POST', headers }
                    );
                    span.setAttr('http.response.status_code', status);
                    return status;
                  }
                );
                // Answered, taken or not: the checker no longer competes with it.
                warm();
                return status;
              }),
            log: (entry) => void base.log.event(presenceLog, entry),
          });
          // The agent shows online in Macro for as long as it runs.
          stayOnline({
            onOnline: online.report,
            open: () => {
              const socket = new WebSocket(presence, {
                headers: { 'x-macro-user-api-key': apiKey },
              });
              return {
                send: (data) => socket.send(data),
                isOpen: () => socket.readyState === openState,
                onOpen: (handle) => socket.addEventListener('open', handle),
                onClose: (handle) =>
                  socket.addEventListener('close', ({ code, reason }) =>
                    handle(code, reason)
                  ),
              };
            },
            log: (entry) => void base.log.event(presenceLog, entry),
          });
          // The standing schedules exist before anything fires; ones the agent changed are left alone.
          await phase('agent.start.schedules', async () => {
            await ensureSchedules(assistant.decorations.schedules);
            // A restart still pending gets its check back, removed or paused.
            await armRestartIfPending(assistant.decorations);
          });
          // A new agent's first wake is to ask its owner who it is.
          await phase('agent.start.introduction', () =>
            ensureIntroduction(base, assistant.decorations.schedules)
          );
          // No wake of an earlier process runs any more: its records go (a job's notes stay for its next run), before any wake starts.
          await phase('agent.start.steer', () => resetSteer(steer));
          const systemPrompt = await phase('agent.start.charter', async () =>
            charter({
              principles: await readPrinciples(base),
              standing: (await base.disk.read(base.config.charter)) ?? '',
            })
          );
          const started = outsideStart.run(() =>
            assistant.run(parallel({ systemPrompt, ...scripts }))
          );
          // Built, credentials read, presence open, sources started and chat
          // hearing Macro: a healthy boot, so the launcher's rollback starts
          // from this HEAD. One that can't hear in time while Macro answers
          // exits, as a failed boot; while Macro is down it waits.
          await phase('agent.start.healthy', async (span) => {
            const { macroDownChecks } = await markHealthy({
              git: (args) => {
                const { argv, env } = gitCommand(
                  'git',
                  base.config.root,
                  args,
                  gitTrustOf(base)
                );
                return base.shell.run(argv, { env });
              },
              disk: base.disk,
              file: files.lastGood,
              listening: assistant.decorations.chat.listening,
              macroAnswers: answersHealth(
                [hosts.auth, hosts.connection].filter(
                  (host): host is string => host !== undefined
                )
              ),
              sleep: (milliseconds) => Bun.sleep(milliseconds),
              now: () => Date.now(),
            });
            span.setAttr('agent.start.macro_down_checks', macroDownChecks);
            await reportRuntimeReady();
          });
          // Warmed by now if presence opened; if not, from here.
          warm();
          // Wrapped, so the start's span ends here instead of awaiting the loop.
          return { running: started };
        },
        [
          { name: 'agent.start.load', end: loadedAt },
          { name: 'agent.start.telemetry', start: loadedAt, end: telemetryAt },
        ],
        // Keys of agent.json this runtime ignores: a newer template's, or a typo.
        base.config.unknownSettings.length === 0
          ? {}
          : { 'settings.unknown_keys': base.config.unknownSettings.join(',') }
      ),
    {
      flush: () => Telemetry.flush(),
      wait: (ms) => Bun.sleep(ms),
      report: (message) => console.error(message),
      exit: (code) => process.exit(code),
    }
  );
  await running;
};

// Spans export only when the computer names an OTLP endpoint.
await startTelemetry({
  environment: process.env,
  agent: base.config.me,
  // Only the agent's own process keeps its spans to read: a command's would
  // keep them for nobody.
  ...(command === 'run' ? { ring: base.ring } : {}),
});
const telemetryAt = Date.now();

switch (command) {
  case undefined:
    fail(usage);
    break;
  case 'run':
    await run();
    break;
  case 'list':
    print(summarize((await built()).capabilities));
    break;
  case 'describe':
    print(
      await describe((await built()).capabilities, rest, scripts.signatures)
    );
    break;
  case 'exec': {
    // With the flag, the result is one marked line, for the agent's process that ran this one.
    const marked = rest[0] === resultFlag;
    const [file] = marked ? rest.slice(1) : rest;
    const source =
      file === undefined || file === '-'
        ? await Bun.stdin.text()
        : await Bun.file(file).text();
    // What ends this process before its script returns: its time limit (the
    // agent's process sends SIGTERM, then SIGKILL after `stopGraceMs`), or a
    // promise the script left rejected or an exception nothing caught (each
    // ends a Bun process at once). Its span then ends with the reason and is
    // flushed like any other, so the steps the agent's process ran for it
    // (`browser.step`) keep their parents.
    // Only while the script runs: a failure of this command's own after it
    // ends the process as it always did.
    let interrupt: (interruption: Interruption) => void = () => undefined;
    const interrupted = new Promise<Interruption>((resolve) => {
      interrupt = resolve;
    });
    const stopped = () => interrupt({ kind: 'stopped' });
    const rejected = (error: unknown) =>
      interrupt({ kind: 'unhandled_rejection', error });
    const thrown = (error: unknown) =>
      interrupt({ kind: 'uncaught_exception', error });
    process.once('SIGTERM', stopped);
    process.on('unhandledRejection', rejected);
    process.on('uncaughtException', thrown);
    const stopListening = () => {
      process.off('unhandledRejection', rejected);
      process.off('uncaughtException', thrown);
    };
    // Under the agent process's script span, so the run is one trace.
    const executed = await underParent(process.env, () =>
      trace('agent.capability_script.exec', async (span) => {
        const run = async (): Promise<Executed> => {
          // Building the context is the same work for every script: its own
          // span, so a slow start shows apart from the script's own calls.
          const { decorations } = await trace(
            'agent.capability_script.context',
            () => built()
          );
          // The agent's process checked this script already, if it says so
          // and the hash is this text's: then it isn't checked again here.
          const checked = process.env[checkedVariable];
          span.set(
            'agent.script_checked_before',
            checked !== undefined && sourceHash(source) === checked
          );
          return execute(decorations, loadScript(checked))(source);
        };
        const ran = await Promise.race([
          run(),
          interrupted.then((interruption): Executed => {
            span.set('agent.script_interrupted', interruption.kind);
            return interruptedScript(interruption);
          }),
        ]);
        span.set('agent.script_outcome', ran.kind);
        // Why it failed, as a class: the error's text went to the agent.
        if (ran.kind === 'failed' && ran.reason !== undefined)
          span.set('agent.script_failure', ran.reason);
        return ran;
      })
    ).finally(() => {
      stopListening();
      return flushBeforeExit();
    });
    if (marked) process.stdout.write(resultLine(executed));
    else printMasked(executed);
    process.exit(executed.kind === 'succeeded' ? 0 : 1);
    break;
  }
  case workerCommand: {
    // Persistent warm script worker: read and scrub the per-worker framing
    // nonce before loading capabilities so no script can forge a reply line,
    // build decorations once, then run JSON-line requests from stdin one at a
    // time without paying cold Bun startup or per-script OTel flush latency.
    const workerNonce = process.env[workerNonceVariable] ?? '';
    delete process.env[workerNonceVariable];
    const { decorations } = await built();
    let activeInterrupt: ((interruption: Interruption) => void) | undefined;
    let exiting = false;
    const exitAfterFlush = (code: number): void => {
      if (exiting) return;
      exiting = true;
      void flushBeforeExit().finally(() => process.exit(code));
    };
    process.on('SIGTERM', () => {
      if (activeInterrupt !== undefined) activeInterrupt({ kind: 'stopped' });
      else exitAfterFlush(0);
    });
    process.on('unhandledRejection', (error: unknown) => {
      if (activeInterrupt !== undefined)
        activeInterrupt({ kind: 'unhandled_rejection', error });
      else exitAfterFlush(1);
    });
    process.on('uncaughtException', (error: unknown) => {
      if (activeInterrupt !== undefined)
        activeInterrupt({ kind: 'uncaught_exception', error });
      else exitAfterFlush(1);
    });

    process.stdout.write(`${workerReadyMarker(workerNonce)}\n`);

    const lines = createInterface({
      input: process.stdin,
      crlfDelay: Infinity,
    });
    for await (const raw of lines) {
      if (raw.trim() === '') continue;
      let json: unknown;
      try {
        json = JSON.parse(raw);
      } catch {
        continue;
      }
      const parsed = WorkerRequest.safeParse(json);
      if (!parsed.success) continue;
      const request = parsed.data;

      if (request.wakeId === undefined) delete process.env[wakeVariable];
      else process.env[wakeVariable] = request.wakeId;
      if (request.invocationId === undefined)
        delete process.env[invocationVariable];
      else process.env[invocationVariable] = request.invocationId;

      const effects =
        request.wakeId !== undefined && request.invocationId !== undefined
          ? relayedEffects({
              relay: await base.relay(),
              wakeId: request.wakeId,
              invocationId: request.invocationId,
              fetch: (req) => fetch(req),
            })
          : unrecorded;

      let interruption: Interruption | undefined;
      const interrupted = new Promise<Interruption>((resolve) => {
        activeInterrupt = (event) => {
          if (interruption !== undefined) return;
          interruption = event;
          resolve(event);
        };
      });

      const traceEnv =
        request.traceparent === undefined
          ? {}
          : { [traceparentVariable]: request.traceparent };

      let executed: Executed;
      try {
        executed = await withEffects(effects, () =>
          inWake(request.wakeId, () =>
            underParent(traceEnv, () =>
              trace('agent.capability_script.exec', async (span) => {
                span.set(
                  'agent.script_checked_before',
                  request.checked !== undefined &&
                    sourceHash(request.source) === request.checked
                );
                const ran = await Promise.race([
                  execute(
                    decorations,
                    loadScript(request.checked)
                  )(request.source),
                  interrupted.then((event): Executed => {
                    span.set('agent.script_interrupted', event.kind);
                    return interruptedScript(event);
                  }),
                ]);
                span.set('agent.script_outcome', ran.kind);
                if (ran.kind === 'failed' && ran.reason !== undefined)
                  span.set('agent.script_failure', ran.reason);
                return ran;
              })
            )
          )
        );
      } finally {
        activeInterrupt = undefined;
        delete process.env[wakeVariable];
        delete process.env[invocationVariable];
      }

      if (interruption?.kind === 'stopped') {
        await flushBeforeExit();
        process.exit(1);
      }
      if (interruption !== undefined) {
        process.stdout.write(
          workerReplyLine(
            { id: request.id, executed, fatal: true },
            workerNonce
          )
        );
        await flushBeforeExit();
        process.exit(1);
      }
      process.stdout.write(
        workerReplyLine({ id: request.id, executed }, workerNonce)
      );
    }

    await flushBeforeExit();
    process.exit(0);
    break;
  }
  default: {
    const assistant = await built();
    const owner = moduleOf(assistant.capabilities, command);
    if (owner === undefined) {
      const capability = assistant.capabilities[command];
      fail(
        capability === undefined
          ? `${command} is not a function of a capability, or a command\n${usage}`
          : `${command} is a ${capability.kind}, not a function: ${capability.summary}`
      );
      break;
    }
    const text = (await input(rest[0])).trim();
    // Under the wake whose shell ran it (`TRACEPARENT`), so its spans join
    // that wake's trace.
    const executed = await underParent(process.env, () =>
      trace('agent.cli.call', async (span) => {
        span.set('agent.cli.function', command);
        const called = await execute(
          assistant.decorations,
          scripts.load
        )(
          calling(
            scripts.script,
            { file: owner.file, name: command },
            text === '' ? undefined : JSON.parse(text)
          )
        );
        span.set('agent.script_outcome', called.kind);
        return called;
      })
    );
    await flushBeforeExit();
    if (executed.kind === 'failed')
      fail(`${command} failed: ${maskSecrets(executed.error).value}`);
    else printMasked(executed.output);
    process.exit(0);
  }
}
