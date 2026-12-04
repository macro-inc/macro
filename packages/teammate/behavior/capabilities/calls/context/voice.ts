/**
 * The real ports of one call: the process, the disk worker, its Pi session,
 * and LiveKit. The area's context calls `voicePorts` once, and the
 * `joinCall` and `replayCall` capabilities use what it returns as
 * `context.voice`.
 *
 * Nothing here loads LiveKit until a call needs it: `livekit()` imports
 * `voiceLive.ts` on first use, so `bin/agent list` and the agent's own
 * process never load its native libraries.
 */
import { readFile } from 'node:fs/promises';
import { Telemetry } from '@macro-inc/observability/core';
import { guards } from '../../../agent/guards/index.ts';
import type { Base } from '../../../context/index.ts';
import type { Work } from '../../../contracts.ts';
import { charter } from '../../../prompt/charter.ts';
import { settings } from '../../heartbeat/config.ts';
import {
  type Git,
  gitCommand,
  gitTrustOf,
  guardRemote,
} from '../../heartbeat/repository.ts';
import { readIdentity } from '../../identity/index.ts';
import { readPrinciples } from '../../identity/principles.ts';
import type { Digest } from '../../jobs/digest.ts';
import type { BehaviorFiles } from '../../settings/registry.ts';
import {
  type Brain,
  type BrainNeeds,
  type BrainPorts,
  brainEnvironment,
  briefing,
  type CallSessions,
  piBrain,
} from '../brain.ts';
import {
  type CallsPaths,
  callsPaths,
  joinCapability,
  voiceFile,
} from '../config.ts';
import { eventLog, trackRecorder } from '../events.ts';
import type { Appraisal, CallPeople, JoinPorts, Outbound } from '../join.ts';
import type { IdList } from '../ledger.ts';
import type { CallApi } from '../macro.ts';
import { callScreen } from '../session.ts';
import type { MakeShare, Placed, PlaceInput, PlaceOutcome } from '../types.ts';
import { currentVoiceFile, voiceFetchMs } from '../voice-file.ts';
import { parseVoice } from '../voices.ts';
import type { WorkingTime } from '../working.ts';
import { callDisk } from './disk.ts';
import type { Live } from './voiceLive.ts';

/** What one call takes from the other parts of calls, and from the areas around it. */
export type VoiceNeeds = {
  readonly api: CallApi;
  /** The outbound ledger: the call being placed, and what became of it. */
  readonly outbound: Outbound;
  /** A DM to who the agent rang, and to whoever asked, when nobody picked up. */
  readonly tellNoAnswer: (placed: Placed) => Promise<void>;
  /** What a placed call opens with, from its reason. */
  readonly openingLine: (reason: string) => string;
  /** Calls the agent was told to leave. */
  readonly hungUp: IdList;
  /** Placing a call: the arbiter decides, and allowed means queued. */
  readonly place: (input: PlaceInput) => Promise<PlaceOutcome>;
  /** The agent's checkout, where its behavior settings are read. */
  readonly behavior: BehaviorFiles;
  /** The share part's tools for one call. Without it, the brain has no screen. */
  readonly makeShare?: MakeShare;
  readonly work: Work;
  /** The jobs a call starts: read, steered and stopped from the call. */
  /** Its voices, and changing its own. */
  readonly voices: BrainPorts['voices'];
  readonly jobs: BrainPorts['jobs'] & {
    readonly digest: (id: string) => Promise<Digest | undefined>;
  };
  readonly people: CallPeople;
  /** What a call's Pi session is opened on. */
  readonly sessions: CallSessions;
};

export type Voice = {
  /** Everything `joinCall` runs over. */
  readonly join: JoinPorts;
  /** Ends this process with a join's code. The disk worker finishes what it can on the way out. */
  readonly exit: (code: number) => void;
  /** Whether this process was started to be one call: `bin/agent joinCall`. */
  readonly ownProcess: () => boolean;
  /** A call's brain. */
  readonly brain: (needs: BrainNeeds) => Brain;
  /** LiveKit, loaded on first use: sessions, voices, the room observer. */
  readonly livekit: () => Promise<Live>;
  /** A call's event log and a recorder on it, on the process's disk worker. */
  readonly log: JoinPorts['log'];
  readonly recorder: JoinPorts['recorder'];
  readonly paths: CallsPaths;
  /** Monotonic milliseconds. */
  readonly monotonic: () => number;
  /** A file's bytes, e.g. a recording to replay. */
  readonly readBytes: (path: string) => Promise<Uint8Array>;
  /** A line on stdout. */
  readonly print: (line: string) => void;
};

const programsDirectory = 'bin';
const agentFile = 'agent';
/** The people area's capability that reads a finished call. */
const appraiseCapability = 'appraiseCall';
/** This area's capability that keeps a finished call's transcript and summary. */
const recordCapability = 'recordCall';
/** `bin/agent` reads its input from stdin only when told to. */
const stdinArgument = '-';

/**
 * A finished call handed on, each in its own detached process so it
 * outlives whoever finished it (a join, or the watcher for a call its
 * rejoin never came back to): the people area's appraisal and this area's
 * record. The events go in on stdin.
 */
export const finishedCalls = ({
  config,
  shell,
  join,
}: Pick<Base, 'config' | 'shell' | 'join'>): Pick<
  JoinPorts,
  'appraise' | 'record'
> => {
  const agentProgram = join(config.root, programsDirectory, agentFile);
  const inBackground = (capability: string, call: Appraisal) => {
    shell.start([agentProgram, capability, stdinArgument], {
      cwd: config.root,
      stdin: JSON.stringify(call),
      detached: true,
    });
  };
  return {
    appraise: (call) => inBackground(appraiseCapability, call),
    record: (call) => inBackground(recordCapability, call),
  };
};

/** Git in the live checkout for the voice file's fetch, as the heartbeat runs it (`gitCommand`). */
const voiceGit = (base: Base): Git => {
  const trust = gitTrustOf(base);
  const run: Git = async (args) => {
    const { argv, env } = gitCommand(
      settings.git,
      base.config.root,
      args,
      trust
    );
    return base.shell.run(argv, {
      env: { ...(await base.environment()), ...env },
      timeoutMs: voiceFetchMs,
    });
  };
  return trust === undefined ? run : guardRemote(run, trust);
};

export const voicePorts = (base: Base, needs: VoiceNeeds): Voice => {
  const { config, state, disk, shell, clock, join } = base;
  const paths = callsPaths({ state, join });
  const monotonic = () => performance.now();
  const print = (line: string) => console.log(line);
  const time: WorkingTime = {
    now: monotonic,
    sleep: clock.sleep,
    wall: () => clock.now().epochMilliseconds,
  };

  let loading: Promise<Live> | undefined;
  const livekit = () => {
    loading ??= (async () => {
      // rtc-node logs debug lines to stdout otherwise, ahead of the line the watcher reads.
      process.env.NODE_ENV ??= 'production';
      const { live } = await import('./voiceLive.ts');
      return live({
        relay: await base.relay(),
        voice: parseVoice(
          await currentVoiceFile({
            git: voiceGit(base),
            readLocal: () => disk.read(join(config.root, voiceFile)),
          })
        ),
        name: config.identity.name,
        time,
      });
    })();
    return loading;
  };

  const brain = (brainNeeds: BrainNeeds) =>
    piBrain(
      {
        ...needs.sessions,
        config,
        charter: async () =>
          charter({
            principles: await readPrinciples(base),
            standing:
              (await disk.read(config.charter).catch(() => undefined)) ?? '',
          }),
        identity: () => readIdentity(base).catch(() => undefined),
        briefing: () =>
          briefing({
            disk,
            shell,
            config,
            state,
            join,
            gitTrust: gitTrustOf(base),
          }),
        environment: async () =>
          brainEnvironment(process.env, {
            ...(await base.relayed()),
            ...(await base.environment()),
          }),
        guards,
        work: needs.work,
        jobs: needs.jobs,
        toolSpan: (tool) => {
          const span = Telemetry.span('call.brain.tool', {
            attributes: { 'gen_ai.tool.name': tool },
          });
          return {
            end: (outcome) => {
              span.setAttr('agent.tool.outcome', outcome);
              span.end();
            },
          };
        },
        place: needs.place,
        postChat: needs.api.postChat,
        voices: needs.voices,
        elapsed: monotonic,
      },
      brainNeeds
    );

  const log: Voice['log'] = ({ file, elapsed, echo }) =>
    eventLog({
      file,
      disk: file === undefined ? undefined : callDisk(),
      elapsed,
      echo,
    });
  const recorder: Voice['recorder'] = ({ path, rate, log: onto, who }) =>
    trackRecorder({
      path,
      rate,
      log: onto,
      disk: onto.disk ?? callDisk(),
      who,
    });

  return {
    join: {
      name: config.identity.name,
      trace: base.trace,
      api: needs.api,
      // Calls hear and speak through the relay: the join fails at once without it, before any token request.
      secrets: async () => {
        await base.relay();
        await base.macro();
      },
      outbound: needs.outbound,
      tellNoAnswer: needs.tellNoAnswer,
      openingLine: needs.openingLine,
      hungUp: needs.hungUp,
      makeShare: needs.makeShare,
      people: needs.people,
      behavior: needs.behavior,
      jobDigest: needs.jobs.digest,
      calledByAgent: () =>
        disk.write(paths.calledByAgent, clock.now().toString()),
      screen: async (input) =>
        (
          await (
            await base.macro()
          ).ai.decide({
            input,
            questions: {
              [callScreen.key]: callScreen.question(config.identity.name),
            },
          })
        ).probabilities[callScreen.key] ?? 0,
      ...finishedCalls(base),
      clock,
      monotonic,
      paths,
      // Whole-file writes here are `writeFile` from node:fs/promises, which
      // waits off the thread: `Bun.write` held a call's thread 15.5 s on a stalled ZFS.
      disk,
      proc: {
        pid: process.pid,
        print,
        complain: (line) => console.error(line),
        onSignal: (signal, handle) => {
          process.on(signal, handle);
        },
      },
      log,
      recorder,
      brain,
      livekit,
    },
    // Its spans go out before it does.
    exit: (code) => void Telemetry.flush().finally(() => process.exit(code)),
    ownProcess: () => process.argv.includes(joinCapability),
    brain,
    livekit,
    log,
    recorder,
    paths,
    monotonic,
    readBytes: async (path) => new Uint8Array(await readFile(path)),
    print,
  };
};
