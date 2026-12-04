/**
 * The agent in one call: the process `bin/agent joinCall '<json>'` runs.
 * Room audio goes to a LiveKit AgentSession (VAD, STT, turns, interruptions,
 * TTS, playout) with one Pi session as its brain, and out on the
 * agent's track. Everything lands in the call's log directory: its events from t=0,
 * and a WAV per voice.
 *
 * This is the orchestration, over ports: `context/voice.ts` builds the real
 * ones, and the tests run it against fakes.
 */

import type { Room } from '@livekit/rtc-node';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import type { Trace } from '../../agent/trace.ts';
import type { Disk } from '../../context/disk.ts';
import type { Digest } from '../jobs/digest.ts';
import { type BehaviorFiles, readBehavior } from '../settings/registry.ts';
import { ringMs } from './arbiter.ts';
import {
  type Brain,
  type BrainNeeds,
  rejoinedNote,
  uninvitedNote,
} from './brain.ts';
import { type CallsPaths, placedLedgerId } from './config.ts';
import {
  chatPollMs,
  liveLine,
  recentMs,
  recentSection,
  unseen,
} from './conversation.ts';
import { type EventLog, type TrackRecorder, watchLoop } from './events.ts';
import { foregroundPollMs, progress, type Watched } from './foreground.ts';
import type { IdList } from './ledger.ts';
import {
  type CallApi,
  type Connection,
  type JoinRequest,
  refusal,
  refusalExits,
} from './macro.ts';
import { agentCallMs } from './peer.ts';
import { type RetryOptions, retry, roomConnect, tokenRetry } from './retry.ts';
import {
  agentVoice,
  type CallRoom,
  inRate,
  nobody,
  type RoomHandlers,
} from './room.ts';
import {
  type Addressing,
  addressing,
  type CallScreen,
  onlyWhatsForAgent,
  type Speakers,
  type Speech,
  sayBeforeLeaving,
} from './session.ts';
import {
  CallEvent,
  type Emit,
  JoinKind,
  type MakeShare,
  type NewPlaceRow,
  type Placed,
  type Speaker,
} from './types.ts';

/** Said when a call with only agents on it reaches its cap. */
export const agentCapLine = "We're out of time, so I'll hang up here. Bye.";
/** Said as it comes back on a call it left to change its voice: the first words in the new one. */
export const backLine = "I'm back. This is my new voice.";
/** What the agent says as it comes in, so people know it's there. */
export const greeting = (name: string): string => `Hi, it's ${name}.`;
/** On a call it chose to join: one line saying who it is, then its name only. */
export const uninvitedGreeting = (name: string): string =>
  `It's ${name}. I'll stay quiet unless someone says my name.`;
/**
 * The agent leaves this long after the last human: at once, give or take a
 * reconnect blip, since nobody is left to talk to.
 */
export const aloneMs = 1500;
/** or this long after joining if nobody came. A call it placed rings for `ringMs` instead. */
export const nobodyMs = 60_000;
/** They've joined; their client needs a moment to subscribe to the agent before the first word. */
export const openDelayMs = 800;
/** `connection.leave()` is waited for this long: the helper's own doesn't wait, and exiting would cut it off. */
export const leaveSeatMs = 3000;
/** After hang_up: the goodbye is still in flight when the tool fires, */
const goodbyeStartMs = 300;
/** and it gets this long to finish playing. */
const goodbyeMostMs = 8000;
const goodbyePollMs = 100;
const aloneCheckMs = 250;
/** The exit code of a join that failed for a reason Macro didn't name. */
export const failedExit = 1;
/** The exit code of a join that left to come straight back (a new voice): the watcher starts it again at once. */
export const rejoinExit = 81;

/** A join's input, parsed again from a join process's arguments by the watcher. */
export const JoinInput = z.object({
  kind: JoinKind,
  /** The channel's id, or the meeting's invitation token. */
  id: z.string().min(1),
  /** The live call, which the watcher passes so events start before the room; `place-<id>` for a call it is placing. */
  callId: z.string().optional(),
  /** Nobody asked the agent here: the reason it chose to go. */
  uninvited: z.string().optional(),
  /** Leave the call it's in for this one. Only when the arbiter decided so. */
  onOtherCall: z.literal('switch').optional(),
  /** Disconnect a connection this identity already has. Only when no join of its own is alive. */
  replace: z.boolean().optional(),
  /** It just left this call to come back with a new voice: no hello, it says it's back. */
  rejoined: z.literal(true).optional(),
  /** Also print every event. */
  echo: z.boolean().optional(),
});
export type JoinInput = z.infer<typeof JoinInput>;

/** How a join ended. `code` is what the process exits with: the watcher reads why from it. */
export type Outcome = {
  readonly callId?: string;
  readonly dir?: string;
  readonly code: number;
  readonly why: string;
};

/** The outbound ledger, as much as a call the agent is placing needs. */
export type Outbound = {
  /** The call it was asked to place and hasn't finished, seated under this id (`place-<ledger id>`). */
  readonly pending: (callId: string) => Promise<Placed | undefined>;
  readonly add: (row: NewPlaceRow) => Promise<void>;
};

/** The voice session of one call. */
export type CallSession = Speech & {
  /** Starts hearing and speaking in the connected room. */
  readonly start: (room: Room) => Promise<void>;
  /** Whether the agent is speaking, or about to. */
  readonly busy: () => boolean;
  /**
   * One 20 ms frame of a human's microphone, at the room's rate. Once two
   * humans are in, each gets a listener of their own, so it hears everyone,
   * not only the person the session is linked to.
   */
  readonly hear: (who: string, name: string, frame: Int16Array) => void;
  /** Someone left: their listener goes. */
  readonly gone: (who: string) => void;
  /** Whether everyone else on the call is another AI agent. */
  readonly agentsOnly: () => boolean;
  /** The agent is leaving: another agent on the call hears it is done, and doesn't answer. */
  readonly bye: () => void;
  readonly close: () => Promise<void>;
};

export type SessionNeeds = {
  readonly brain: Brain;
  readonly speakers: Speakers;
  readonly addressing: Addressing;
  readonly emit: Emit;
  /** Milliseconds since the join started. */
  readonly now: () => number;
  readonly card: (who: string, alone: boolean) => Promise<string>;
  /** Another agent on the call said it is done: leave without answering. */
  readonly peerDone: () => void;
};

/** The people area, as much as a call uses: what the agent knows of whoever is speaking. Never throws. */
export type CallPeople = {
  readonly cards: (
    ids: readonly string[],
    purpose: 'call',
    options?: { readonly alone?: boolean }
  ) => Promise<string>;
};

/** What the people area's `appraiseCall` capability is given: the call, and what was said on it. */
export type Appraisal = {
  readonly callId: string;
  /** The channel of a channel's call. */
  readonly channelId?: string;
  /** The call's event log lines that say what was said: `turn.heard` (who, text) and `brain.text` (text). */
  readonly events: readonly CallEvent[];
};

/** The events an appraisal reads. */
const saidEvents: readonly string[] = ['turn.heard', 'brain.text'];

/** What the join that left for a new voice carried over; none when it left nothing readable. */
export const carriedOver = async (
  disk: Pick<Disk, 'read'>,
  path: string
): Promise<readonly CallEvent[]> => {
  const text = await disk.read(path).catch(() => undefined);
  if (text === undefined) return [];
  try {
    const parsed = z.array(CallEvent).safeParse(JSON.parse(text));
    return parsed.success ? parsed.data : [];
  } catch {
    return [];
  }
};

/** What a call takes from LiveKit. */
export type CallKit = {
  /** Watches a connected room. */
  readonly room: (room: Room, emit: Emit, handlers: RoomHandlers) => CallRoom;
  readonly session: (needs: SessionNeeds) => Promise<CallSession>;
  /** Releases LiveKit's native side. */
  readonly dispose: () => Promise<void>;
};

export type LeaveSignal = 'SIGUSR2' | 'SIGTERM' | 'SIGINT';

/** This process, as much as a join touches. */
export type Proc = {
  readonly pid: number;
  /** A line on stdout. */
  readonly print: (line: string) => void;
  /** A line on stderr. */
  readonly complain: (line: string) => void;
  readonly onSignal: (signal: LeaveSignal, handle: () => void) => void;
};

export type JoinPorts = {
  /** Spans: leaving is one, with why. */
  readonly trace: Trace;
  /** The agent's name: how it greets, and what it answers to. */
  readonly name: string;
  readonly api: Pick<
    CallApi,
    'join' | 'publishScreen' | 'me' | 'messagesSince'
  >;
  /** Makes Macro ready (its key decrypted), so the token request's deadline is spent on the request. */
  readonly secrets: () => Promise<void>;
  readonly outbound: Outbound;
  /** Tells the person it rang, and whoever asked, that nobody picked up. */
  readonly tellNoAnswer: (placed: Placed) => Promise<void>;
  /** What the agent opens a call it placed with, from its reason. */
  readonly openingLine: (reason: string) => string;
  /** Calls the agent was told to leave: never rejoined. */
  readonly hungUp: Pick<IdList, 'add'>;
  readonly makeShare?: MakeShare;
  readonly people: CallPeople;
  /** The agent's checkout, where its behavior settings are read (`config/behavior.json`). */
  readonly behavior: BehaviorFiles;
  /** A job's record, for the jobs a call starts and watches. */
  readonly jobDigest: (id: string) => Promise<Digest | undefined>;
  /** How often the call reads its jobs; `foregroundPollMs` unless a test says. */
  readonly jobPollMs?: number;
  /** Another agent called: a call from an agent never leads to a call to another (`chain` in the arbiter). */
  readonly calledByAgent: () => Promise<void>;
  /** Macro's `ai.decide`, for whether a line on a group call is for the agent. Without it, only the rule: its name, or a follow-up. */
  readonly screen?: CallScreen;
  /** Hands a finished call to the people area, in a process that outlives this one. */
  readonly appraise: (call: Appraisal) => void;
  /** Keeps the finished call (`recordCall`) for the agent's other runs, in a process that outlives this one. */
  readonly record: (call: Appraisal) => void;
  readonly clock: Clock;
  /** Monotonic milliseconds. */
  readonly monotonic: () => number;
  /** How often the call reads its conversation for new messages; `chatPollMs` unless a test says. */
  readonly chatPollMs?: number;
  readonly paths: CallsPaths;
  readonly disk: Pick<Disk, 'read' | 'write' | 'remove'>;
  readonly proc: Proc;
  readonly log: (needs: {
    readonly file?: string;
    readonly elapsed: () => number;
    readonly echo?: (line: string) => void;
  }) => EventLog;
  readonly recorder: (needs: {
    readonly path: string;
    readonly rate: number;
    readonly log: EventLog;
    readonly who: string;
  }) => TrackRecorder;
  readonly brain: (needs: BrainNeeds) => Brain;
  /** LiveKit, loaded when a call needs it: nothing else in the agent's process pays for its native libraries. */
  readonly livekit: () => Promise<CallKit>;
};

/**
 * The seat in the call, retried with a deadline per attempt; every attempt is
 * an event. A token request can hang for most of a minute, and a caller
 * hears nothing meanwhile. A refusal is Macro's answer, so it isn't retried.
 */
export const seat = (
  api: Pick<CallApi, 'join'>,
  request: JoinRequest,
  emit: Emit,
  clock: Clock,
  options: RetryOptions = tokenRetry
): Promise<Connection> =>
  retry(() => api.join(request), {
    ...options,
    clock,
    shouldRetry: (error) => refusal(error) === null,
    onAttempt: (attempt) => emit('join.token', { ...attempt }),
  });

/** Why the agent should leave now, if it should: once the last human has been gone `aloneMs`, 60 s if nobody came, the ring time if nobody answered. */
export const leaveReason = ({
  humanCame,
  placing,
  aloneForMs,
}: {
  readonly humanCame: boolean;
  readonly placing: boolean;
  readonly aloneForMs: number;
}): string | undefined => {
  if (humanCame) return aloneForMs > aloneMs ? 'everyone left' : undefined;
  if (placing) return aloneForMs > ringMs ? 'no answer' : undefined;
  return aloneForMs > nobodyMs ? 'nobody came' : undefined;
};

const ignore = () => undefined;
const message = (error: unknown): string =>
  error instanceof Error ? error.message : String(error);

/**
 * Joins one call and resolves when it is over, with the code the process
 * should exit with.
 */
export const joinCall = async (
  ports: JoinPorts,
  input: JoinInput
): Promise<Outcome> => {
  const { api, outbound, hungUp, clock, disk, paths, proc, monotonic } = ports;
  const { kind, id } = input;
  const uninvited = input.uninvited !== undefined;
  const began = monotonic();
  const elapsed = () => monotonic() - began;
  const openLog = (callId: string | undefined) =>
    ports.log({
      file: callId === undefined ? undefined : paths.events(callId),
      elapsed,
      echo: input.echo === true ? proc.print : undefined,
    });
  // With the watcher's call id, events start now, so a join that fails before
  // the room still shows in the call's report.
  let log = openLog(input.callId);
  if (input.callId !== undefined)
    await disk.write(paths.pid(input.callId), String(proc.pid)).catch(ignore);

  const failed = (
    stage: string,
    error: unknown,
    where: { readonly callId?: string; readonly dir?: string } = {}
  ): Outcome => {
    const reason = refusal(error);
    if (reason === 'ended') {
      // The call is over: nothing failed, and there is nothing to retry.
      log.emit('join.gone', { stage });
      log.close();
      return { ...where, code: refusalExits.ended, why: 'the call ended' };
    }
    if (reason !== null) log.emit('join.refusal', { reason, stage });
    log.emit('join.failed', { stage, error: message(error) });
    log.close();
    proc.complain(`join failed (${stage}): ${message(error)}`);
    return {
      ...where,
      code: reason === null ? failedExit : refusalExits[reason],
      why: `join failed (${stage}): ${reason ?? message(error)}`,
    };
  };

  log.emit('join.start', { kind, id, pid: proc.pid });
  try {
    await ports.secrets();
    log.emit('join.secrets', { ms: Math.round(elapsed()) });
  } catch (error) {
    return failed('secrets', error);
  }

  // A call it's placing (`place-<id>`): the token request below is what rings them.
  const placing =
    input.callId !== undefined && placedLedgerId(input.callId) !== null;
  const placed =
    placing && input.callId !== undefined
      ? await outbound.pending(input.callId).catch(ignore)
      : undefined;
  if (placing && placed === undefined)
    return failed('place', new Error(`no pending ${input.callId}`));

  // The token request evicts the agent from anything else this identity is in, so
  // it fails on another call unless the arbiter said to switch. A join by
  // call id can't start a call: only a placed one may ring anybody.
  let connection: Connection;
  try {
    connection = await seat(
      api,
      {
        kind,
        id,
        callId: placing ? undefined : input.callId,
        placed: placing ? true : undefined,
        onOtherCall: input.onOtherCall ?? 'fail',
        replace: input.replace,
      },
      log.emit,
      clock
    );
  } catch (error) {
    return failed('token', error);
  }

  const callId = connection.callId;
  const dir = paths.call(callId);
  const where = { callId, dir };
  const leaveSeat = () =>
    Promise.race([connection.leave().catch(ignore), clock.sleep(leaveSeatMs)]);

  if (placed !== undefined)
    await outbound
      .add({ id: placed.id, event: 'joined', callId })
      .catch(ignore);
  if (input.callId === undefined || placed !== undefined) {
    // The room's id is only known now: the rest goes in its directory.
    log.close();
    log = openLog(callId);
    await disk.write(paths.pid(callId), String(proc.pid)).catch(ignore);
  }
  // What was said, kept for the people area as the log has it: uninvited,
  // that is only what was said to the agent.
  const said: CallEvent[] = [];
  // Back with a new voice (or a retry of that rejoin): the call so far was
  // said to the join that left, and its record is this one's to make, so it
  // starts from what that saw.
  const carried = await carriedOver(disk, paths.carried(callId));
  if (carried.length > 0) {
    said.push(...carried);
    await disk.remove(paths.carried(callId)).catch(ignore);
  }
  const logged: Emit = (type, data) => {
    if (saidEvents.includes(type))
      said.push({
        t: log.now(),
        type,
        ...data,
        // The speaker by name, for the transcript: never an id.
        ...(type === 'turn.heard'
          ? { name: names.get(String(data?.who)) ?? 'Someone' }
          : {}),
      });
    log.emit(type, data);
  };
  const emit = uninvited ? onlyWhatsForAgent(logged) : logged;
  emit('call.start', { kind, id, room: callId, pid: proc.pid });
  const stopLoopWatch = watchLoop(log.emit, monotonic);
  // The call id, so the watcher can map its process to the call.
  proc.print(JSON.stringify(where));

  const recorders = new Map<string, TrackRecorder>();
  const record = (who: string, frame: Int16Array) => {
    const recorder =
      recorders.get(who) ??
      ports.recorder({
        path: paths.recording(callId, who),
        rate: inRate,
        log,
        who,
      });
    recorders.set(who, recorder);
    recorder.write(frame);
  };

  const over = Promise.withResolvers<Outcome>();
  let live: Room | undefined;
  let kit: CallKit | undefined;
  let room: CallRoom | undefined;
  let session: CallSession | undefined;
  let finished = false;
  let started = false;
  let opened = false;
  // Who's here: the agent leaves as the last human goes, or 60 s if nobody came.
  let humanHere = false;
  let aloneSince: number | undefined = monotonic();

  const speaker = (): Speaker | undefined =>
    room === undefined
      ? undefined
      : { id: room.lastSpeaker()[0], alone: room.humans().length === 1 };

  /** What the call showed about the people on it, for the people area. */
  const appraise = async () => {
    const channelId = kind === 'channel' ? id : undefined;
    ports.appraise({ callId, channelId, events: said });
    ports.record({ callId, channelId, events: said });
  };

  /** Leaves the call; `code` is what the process exits with (`rejoinExit` to come straight back). */
  const finish = async (why: string, code = 0): Promise<void> => {
    if (finished) return;
    finished = true;
    await ports.trace('calls.leave', async (span) => {
      span.set('call.id', callId);
      span.set('call.leave_reason', why);
      span.set('call.human_joined', humanHere);
      if (code === rejoinExit) span.set('call.rejoin', true);
      await leaving(why, code);
    });
  };

  const leaving = async (why: string, code: number): Promise<void> => {
    emit('call.leave', { why });
    clearInterval(aloneCheck);
    clearInterval(chatWatch);
    clearInterval(jobWatch);
    clearTimeout(agentCap);
    stopLoopWatch();
    if (placed !== undefined) {
      await outbound
        .add({
          id: placed.id,
          event: humanHere ? 'ended' : 'no_answer',
          callId,
          why,
        })
        .catch(ignore);
      if (!humanHere) await ports.tellNoAnswer(placed).catch(ignore);
    }
    await share?.stop().catch(ignore);
    await session?.close().catch(ignore);
    await room?.leave();
    await leaveSeat();
    await brain.close().catch(ignore);
    for (const recorder of recorders.values()) recorder.close();
    emit('call.end');
    log.close();
    // Coming straight back: the join that ends the call records it, from
    // what was said here too.
    if (code === rejoinExit)
      await disk
        .write(paths.carried(callId), JSON.stringify(said))
        .catch(ignore);
    else await appraise().catch(ignore);
    await kit?.dispose().catch(ignore);
    over.resolve({ ...where, code, why });
  };

  const aloneCheck = setInterval(() => {
    if (aloneSince === undefined) return;
    const why = leaveReason({
      humanCame: humanHere,
      placing: placed !== undefined,
      aloneForMs: monotonic() - aloneSince,
    });
    if (why !== undefined) void finish(why);
  }, aloneCheckMs);
  // Two agents never talk forever: a call with only agents on it ends at the cap.
  const agentCap = setTimeout(() => {
    const speech = session;
    if (speech === undefined || !speech.agentsOnly()) return;
    emit('call.agent_cap', { ms: agentCallMs });
    void (async () => {
      speech.bye();
      await speech
        .say(agentCapLine, { allowInterruptions: false })
        .catch(ignore);
      await leaveAfterGoodbye('agent call time cap');
    })();
  }, agentCallMs);

  // Every limit on what sharing shows is the share part's; a call only hands it the room and the voice.
  const share = ports.makeShare?.({
    room: () => {
      if (live === undefined) throw new Error("the room isn't connected yet");
      return live;
    },
    publish: api.publishScreen,
    say: (line) =>
      session === undefined
        ? Promise.reject(new Error('no voice yet'))
        : session.say(line),
    uninvited,
    emit,
  });

  /** Once what it's saying has played: out for good (told to hang up), or out to come straight back. */
  const leaveAfterSaying = async (why: string, code: number) => {
    const until = monotonic() + goodbyeMostMs;
    await clock.sleep(goodbyeStartMs);
    while (monotonic() < until && session?.busy() === true)
      await clock.sleep(goodbyePollMs);
    await finish(why, code);
  };
  const leaveAfterGoodbye = async (why = 'hang_up tool') => {
    session?.bye();
    await hungUp.add(callId).catch(ignore);
    await leaveAfterSaying(why, 0);
  };
  /**
   * Its voice changed: a call speaks with the voice it joined with, so it
   * leaves and the watcher brings it straight back in the new one. Only
   * with a person here to come back to: a call it placed would ring again,
   * and an agent left alone hangs up.
   */
  const rejoinForVoice = (): boolean => {
    const speech = session;
    if (
      placed !== undefined ||
      speech === undefined ||
      speech.agentsOnly() ||
      (room?.humans().length ?? 0) === 0
    ) {
      emit('call.voice_next_call');
      return false;
    }
    emit('call.voice_rejoin');
    void leaveAfterSaying('new voice', rejoinExit);
    return true;
  };
  /** The other agent said it's done: no answer, just out once anything in flight has played. */
  const leaveAfterPeer = async () => {
    emit('call.peer_done');
    await leaveAfterGoodbye('the other agent hung up');
  };

  // The conversation the call belongs to: its recent messages for the brain's
  // first message, and every new one, as it comes, for its next turn.
  const conversationId = kind === 'channel' ? id : undefined;
  const seenMessages = new Set<string>();
  const joinedAt = clock.now();
  const me = api.me().catch(() => '');
  const recent =
    conversationId === undefined
      ? undefined
      : async () => {
          const messages = await api.messagesSince(
            conversationId,
            joinedAt.subtract({ milliseconds: recentMs })
          );
          unseen(messages, seenMessages);
          emit('chat.recent', { messages: messages.length });
          return recentSection(messages, await me);
        };
  const addressed = addressing({
    name: ports.name,
    nameOnly: uninvited,
    screen: ports.screen,
  });
  let reading = false;
  const chatWatch = setInterval(() => {
    if (conversationId === undefined || reading || finished) return;
    reading = true;
    void (async () => {
      try {
        const fresh = unseen(
          await api.messagesSince(conversationId, joinedAt),
          seenMessages
        );
        const mine = await me;
        for (const message of fresh) addressed.noted(liveLine(message, mine));
        if (fresh.length > 0) emit('chat.live', { messages: fresh.length });
      } catch (error) {
        emit('chat.read_failed', { error: message(error) });
      } finally {
        reading = false;
      }
    })();
  }, ports.chatPollMs ?? chatPollMs);
  // Work asked for on the call runs now, and the call hears how it goes.
  let watching: Watched[] = [];
  let checkingJobs = false;
  const jobWatch = setInterval(() => {
    if (checkingJobs || finished || watching.length === 0) return;
    checkingJobs = true;
    void (async () => {
      try {
        const next: Watched[] = [];
        for (const job of watching) {
          const { say, next: now } = progress(
            job,
            await ports.jobDigest(job.id).catch(() => undefined)
          );
          for (const line of say) {
            emit('job.update', { job: job.id, chars: line.length });
            addressed.said(line);
            void session?.say(line).catch(ignore);
          }
          if (!now.over) next.push(now);
        }
        watching = next;
      } finally {
        checkingJobs = false;
      }
    })();
  }, ports.jobPollMs ?? foregroundPollMs);

  const brain = ports.brain({
    callId,
    onHandOff: ({ id: job, label }) => {
      watching = [...watching, { id: job, label, said: 0, over: false }];
      emit('job.watch', { job });
    },
    speakerName: () => {
      const who = speaker()?.id;
      return (
        (who === undefined ? undefined : names.get(who)) ??
        'someone on the call'
      );
    },
    channel: kind === 'channel' ? id : undefined,
    recent,
    placed:
      placed === undefined
        ? undefined
        : {
            target: placed.target,
            asker: placed.asker,
            opening: ports.openingLine(placed.reason),
          },
    note:
      [
        input.uninvited === undefined
          ? undefined
          : uninvitedNote(input.uninvited),
        input.rejoined === true ? rejoinedNote : undefined,
      ]
        .filter((line) => line !== undefined)
        .join(' ') || undefined,
    speaker,
    share,
    emit,
    onHangUp: () => void leaveAfterGoodbye(),
    onVoiceChanged: rejoinForVoice,
  });
  const warm = brain
    .start()
    .catch((error: unknown) =>
      emit('brain.error', { error: `start: ${message(error)}` })
    );

  // It says why as soon as they're on; a placed call has nobody to greet until then.
  // The opening is the voice's own `say`, not the brain: the reason is already written.
  const open = () => {
    const speech = session;
    if (
      placed === undefined ||
      opened ||
      !started ||
      !humanHere ||
      speech === undefined
    )
      return;
    opened = true;
    setTimeout(
      () => void speech.say(ports.openingLine(placed.reason)).catch(ignore),
      openDelayMs
    );
  };

  /** Whether its behavior settings have it say hello as it joins. */
  const greets = async (): Promise<boolean> => {
    const { settings, problem } = await readBehavior(ports.behavior);
    if (problem !== undefined) emit('call.settings_invalid', { why: problem });
    return settings.greetOnJoin;
  };

  /** Display names, for the transcript the screen reads. */
  const names = new Map<string, string>();
  const handlers: RoomHandlers = {
    joined: (who, name) => {
      names.set(who, name);
      if (placed !== undefined && !humanHere) {
        void outbound
          .add({ id: placed.id, event: 'answered', callId })
          .catch(ignore);
        emit('call.answered');
      }
      humanHere = true;
      aloneSince = undefined;
      open();
    },
    left: (who) => {
      session?.gone(who);
      if (room?.humans().length === 0) aloneSince = monotonic();
    },
    // Uninvited, no voice is kept: these people didn't ask for the agent.
    audio: (who, frame) => {
      if (!uninvited) record(who, frame);
      // Its own voice comes here too, for the recording; it doesn't listen to itself.
      if (who !== agentVoice) session?.hear(who, names.get(who) ?? who, frame);
    },
    ownVoice: agentVoice,
    disconnected: (reason) => void finish(`disconnected: ${reason}`),
  };

  // The watcher moving the agent: say why to the people here, then go. No line, or nobody to hear it: just go.
  const leaveSaying = async () => {
    const file = paths.leave(proc.pid);
    const line = (await disk.read(file).catch(ignore)) ?? '';
    const said =
      line === '' ||
      !started ||
      session === undefined ||
      (await sayBeforeLeaving({
        line,
        speech: session,
        humans: room?.humans().length ?? 0,
        emit,
        sleep: clock.sleep,
      }));
    // What's left, the watcher posts in the call's channel instead.
    if (said) await disk.remove(file).catch(ignore);
    await finish(`moving: ${line}`);
  };
  proc.onSignal('SIGUSR2', () => void leaveSaying());
  proc.onSignal('SIGTERM', () => void finish('SIGTERM'));
  proc.onSignal('SIGINT', () => void finish('SIGINT'));

  /** A join that got a seat and then couldn't use it: give the seat back, so Macro doesn't hold the agent "in" this call. */
  const abandon = async (stage: string, error: unknown): Promise<Outcome> => {
    finished = true;
    clearInterval(aloneCheck);
    clearInterval(chatWatch);
    clearInterval(jobWatch);
    clearTimeout(agentCap);
    stopLoopWatch();
    await session?.close().catch(ignore);
    await room?.leave();
    await leaveSeat();
    await brain.close().catch(ignore);
    for (const recorder of recorders.values()) recorder.close();
    return failed(stage, error, where);
  };

  let voice: CallSession;
  try {
    kit = await ports.livekit();
    voice = await kit.session({
      brain,
      speakers: {
        humans: () => room?.humans().length ?? 0,
        current: () => room?.lastSpeaker() ?? nobody,
      },
      addressing: addressed,
      emit,
      now: log.now,
      card: (who, alone) => ports.people.cards([who], 'call', { alone }),
      peerDone: () => void leaveAfterPeer(),
    });
  } catch (error) {
    return abandon('voice', error);
  }
  session = voice;
  // Told to leave before there was a voice: `finish` has given the seat back.
  if (finished) {
    await voice.close().catch(ignore);
    return over.promise;
  }

  try {
    // One attempt per process (a Room isn't reconnectable mid-connect); the watcher rejoins fresh.
    const connected = await retry(() => connection.connect(), {
      ...roomConnect,
      clock,
      onAttempt: (attempt) => emit('join.room', { ...attempt }),
    });
    live = connected;
    room = kit.room(connected, emit, handlers);
    // Told to leave while connecting: out of the room again, and done.
    if (finished) {
      await room.leave();
      return over.promise;
    }
    room.present(connection.room);
    await voice.start(connected);
  } catch (error) {
    if (finished) return over.promise;
    return abandon('room', error);
  }
  started = true;
  if (finished) return over.promise;
  if (placed !== undefined) open();
  else if (input.rejoined === true) void voice.say(backLine).catch(ignore);
  else if (uninvited)
    void voice.say(uninvitedGreeting(ports.name)).catch(ignore);
  // Called by another agent: it opens with why it called, so no greeting over it.
  else if (voice.agentsOnly()) {
    emit('call.greeting_skipped');
    await ports.calledByAgent().catch(ignore);
  } else if (await greets()) void voice.say(greeting(ports.name)).catch(ignore);
  else emit('call.greeting_off');
  await warm;
  return over.promise;
};
