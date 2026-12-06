/**
 * LiveKit, for real: the only module that constructs its objects. It is
 * imported lazily (`context/voice.ts`), because loading it loads LiveKit's
 * native libraries, which only a call's own process should pay for.
 *
 * Everything here is thin: the session's options are `voices.ts`, what the
 * agent does at each hook is `session.ts`, what the room observer does is
 * `room.ts`.
 */
import {
  audioFramesFromFile,
  FlushSentinel,
  inference,
  initializeLogger,
  llm,
  voice,
} from '@livekit/agents';
import {
  AudioFrame,
  AudioStream,
  dispose,
  type Participant,
  ParticipantKind,
  type Room,
  type Track,
  TrackKind,
  type TrackPublication,
} from '@livekit/rtc-node';
import { Telemetry } from '@macro-inc/observability/core';
import { context as otelContext } from '@opentelemetry/api';
import type { Brain } from '../brain.ts';
import type { CallKit, CallSession, SessionNeeds } from '../join.ts';
import {
  answerNext,
  decodeTurn,
  encodeEnd,
  encodeText,
  heldUntil,
  isAgent,
  type Measured,
  mostHoldMs,
  type Other,
  onText,
  peerTopic,
  peerTurns,
  talking,
  turnTimes,
} from '../peer.ts';
import type { ReplaySession } from '../replay.ts';
import { replaySpeakers } from '../replay.ts';
import {
  frameMs,
  inRate,
  type Member,
  observeRoom,
  type Publication,
  type RoomFeed,
} from '../room.ts';
import { addressing, agentTurns, logSession, type Turns } from '../session.ts';
import type { Emit } from '../types.ts';
import { sessionOptions, type Voice } from '../voices.ts';
import { clipFrameMs, clipFrames, type WorkingTime } from '../working.ts';
import { gatewayStt, gatewayTts } from './speech.ts';
import type { SpeechRelay } from './speech-socket.ts';

/**
 * The session won't reply without an LLM object. Replies come from
 * `VoiceAgent.llmNode`, so this is never called. A class because LiveKit's
 * `llm.LLM` is abstract and the session wants an instance of it.
 */
export class BrainLlm extends llm.LLM {
  override label(): string {
    return 'teammate-brain';
  }
  override chat(): llm.LLMStream {
    throw new Error('replies come from VoiceAgent.llmNode');
  }
}

const streamOf = <Value>(
  source: AsyncIterable<Value>
): ReadableStream<Value> => {
  const values = source[Symbol.asyncIterator]();
  return new ReadableStream<Value>({
    pull: async (controller) => {
      const read = await values.next();
      if (read.done === true) controller.close();
      else controller.enqueue(read.value);
    },
    cancel: async () => {
      await values.return?.();
    },
  });
};

type AgentTurns = Turns<AudioFrame, FlushSentinel>;

/**
 * The agent as LiveKit's agent. A class because the session takes a
 * `voice.Agent` and calls these overrides; each one only hands over to
 * `session.ts`.
 */
export class VoiceAgent extends voice.Agent {
  readonly #turns: AgentTurns;
  readonly #held: () => Promise<void> | undefined;
  /** `held`: while an answer waits for another agent's reply to finish, when it may play. */
  constructor(
    turns: AgentTurns,
    held: () => Promise<void> | undefined = () => undefined
  ) {
    super({
      instructions: 'The real instructions live in the Pi session of brain.ts.',
    });
    this.#turns = turns;
    this.#held = held;
  }

  /** Addressing: a line that isn't for the agent gets no reply. */
  override async onUserTurnCompleted(
    _chat: llm.ChatContext,
    message: llm.ChatMessage
  ): Promise<void> {
    if (!(await this.#turns.heard(message.textContent ?? '')))
      throw new voice.StopResponse();
  }

  override async llmNode(chat: llm.ChatContext) {
    return this.#turns.reply(chat);
  }

  /** The stock TTS, with the working sound at the head of a segment while tools run. */
  override async ttsNode(
    text: ReadableStream<string> | AsyncIterable<string>,
    settings: voice.ModelSettings
  ) {
    const open = this.#held();
    const frames = this.#turns.speak(
      text instanceof ReadableStream ? text : streamOf(text),
      (rest) => voice.Agent.default.ttsNode(this, rest, settings),
      () => this.session.userState === 'speaking'
    );
    return open === undefined ? frames : heldUntil(frames, open);
  }
}

/**
 * One person's listener: LiveKit's own hearing (STT, VAD, turn detection) on
 * their microphone, with no voice and no brain. Each finished line goes to
 * `line`; nothing is ever answered here.
 */
class EarAgent extends voice.Agent {
  readonly #line: (text: string) => void;
  constructor(line: (text: string) => void) {
    super({ instructions: 'Listens only.' });
    this.#line = line;
  }

  override async onUserTurnCompleted(
    _chat: llm.ChatContext,
    message: llm.ChatMessage
  ): Promise<void> {
    const text = message.textContent ?? '';
    if (text.trim() !== '') this.#line(text);
    throw new voice.StopResponse();
  }
}

/** A listener, once its session is up. */
type Ear = {
  readonly push: (frame: Int16Array) => void;
  readonly close: () => Promise<void>;
};

/** A recording as the session's microphone. A class because the session's input must extend `voice.AudioInput`. */
class FedInput extends voice.AudioInput {
  readonly #frames = new TransformStream<AudioFrame, AudioFrame>();
  readonly #writer = this.#frames.writable.getWriter();
  constructor() {
    super();
    this.multiStream.addInputStream(this.#frames.readable);
  }
  push(frame: Int16Array, rate: number): void {
    void this.#writer
      .write(new AudioFrame(frame, rate, 1, frame.length))
      .catch(() => undefined);
  }
}

const member = (participant: Participant): Member => ({
  identity: participant.identity,
  name: participant.name ?? '',
  kind: participant.kind,
  human: participant.kind !== ParticipantKind.AGENT,
  agent: isAgent(participant.attributes),
});

const publication = (published: TrackPublication): Publication<Track> => ({
  sid: published.sid ?? '',
  audio: published.kind === TrackKind.KIND_AUDIO,
  kind: published.kind,
  source: published.source,
  muted: published.muted ?? false,
  track: published.track,
});

/** A connected LiveKit room as the observer reads it. */
export const roomFeed = (room: Room): RoomFeed<Track> => ({
  identity: () => room.localParticipant?.identity,
  members: () =>
    [...room.remoteParticipants.values()].map((participant) => ({
      ...member(participant),
      publications: [...participant.trackPublications.values()].map(
        publication
      ),
    })),
  listen: (listener) => {
    room.on('participantConnected', (participant) =>
      listener.joined(member(participant))
    );
    room.on('participantDisconnected', (participant) =>
      listener.left(member(participant))
    );
    room.on('localTrackPublished', (published) =>
      listener.ownTrack(publication(published))
    );
    room.on('trackPublished', (published, participant) =>
      listener.published(publication(published), member(participant))
    );
    room.on('trackSubscribed', (track, published, participant) =>
      listener.subscribed(
        { ...publication(published), track },
        member(participant)
      )
    );
    room.on('trackUnsubscribed', (_track, published, participant) =>
      listener.unsubscribed(published.sid ?? '', member(participant))
    );
    room.on('trackSubscriptionFailed', (sid, participant, reason) =>
      listener.subscriptionFailed(sid, member(participant), reason)
    );
    room.on('trackMuted', (published, participant) =>
      listener.muted(published.sid ?? '', participant.identity, true)
    );
    room.on('trackUnmuted', (published, participant) =>
      listener.muted(published.sid ?? '', participant.identity, false)
    );
    room.on('activeSpeakersChanged', (speakers) =>
      listener.speakers(speakers.map(({ identity }) => identity))
    );
    room.on('reconnecting', () => listener.reconnecting());
    room.on('reconnected', () => listener.reconnected());
    room.on('disconnected', (reason) => listener.disconnected(String(reason)));
  },
  frames: async function* (track) {
    const reader = new AudioStream(track, {
      sampleRate: inRate,
      numChannels: 1,
      frameSizeMs: frameMs,
    }).getReader();
    for (;;) {
      const read = await reader.read();
      if (read.done) return;
      yield read.value;
    }
  },
  disconnect: () => room.disconnect(),
});

export type LiveNeeds = {
  /** The relay the speech sockets open on: this process holds no key. */
  readonly relay: SpeechRelay;
  readonly voice: Voice;
  /** The agent's name, which speech-to-text is told so it spells it right. */
  readonly name: string;
  readonly time: WorkingTime;
  /** LiveKit's own log level. */
  readonly logLevel?: string;
};

/** Everything a call and a replay take from LiveKit. */
export type Live = CallKit & {
  /** The real session with no voice and a microphone fed by hand, for a replay. */
  readonly replaySession: (needs: {
    readonly brain: Brain;
    readonly emit: Emit;
    readonly now: () => number;
  }) => Promise<ReplaySession>;
};

const defaultLogLevel = 'warn';

export const live = ({
  relay,
  voice: spoken,
  name,
  time,
  logLevel = defaultLogLevel,
}: LiveNeeds): Live => {
  initializeLogger({ pretty: false, level: logLevel });

  /** The session every call runs. Without a voice it only listens, as a replay and a listener do. */
  const makeSession = async (
    options = { voice: true }
  ): Promise<voice.AgentSession> =>
    new voice.AgentSession({
      stt: gatewayStt(relay, name),
      ...(options.voice ? { tts: gatewayTts(relay, spoken) } : {}),
      llm: new BrainLlm(),
      vad: new inference.VAD(),
      ...sessionOptions,
    });

  /** LiveKit's typing clip, ready to loop. No clip (no ffmpeg) means no sound, never a broken call. */
  const loadClip = async (
    sampleRate: number,
    emit: Emit
  ): Promise<readonly AudioFrame[]> => {
    try {
      const size = (sampleRate * clipFrameMs) / 1000;
      const clip: AudioFrame[] = [];
      const reader = audioFramesFromFile(
        voice.getBuiltinAudioPath(voice.BuiltinAudioClip.KEYBOARD_TYPING),
        { sampleRate, numChannels: 1 }
      ).getReader();
      for (;;) {
        const read = await reader.read();
        if (read.done) break;
        for (const samples of clipFrames(read.value.data, size))
          clip.push(new AudioFrame(samples, sampleRate, 1, size));
      }
      emit('sound.loaded', { frames: clip.length });
      return clip;
    } catch (error) {
      emit('sound.unavailable', { error: String(error) });
      return [];
    }
  };

  const session = async ({
    brain,
    speakers,
    addressing: addressed,
    emit,
    now,
    card,
    peerDone,
  }: SessionNeeds): Promise<CallSession> => {
    const made = await makeSession();
    logSession(made, voice.AgentSessionEventTypes, emit);
    const rate = made.tts?.sampleRate;
    let clip: readonly AudioFrame[] = [];
    if (rate !== undefined)
      void loadClip(rate, emit).then((frames) => {
        clip = frames;
      });
    let joined: Room | undefined;
    /** Who the session hears: the person the agent is talking with. */
    const linked = (): readonly [string, string] | undefined => {
      const participant = made._roomIO?.linkedParticipant;
      return participant === undefined
        ? undefined
        : [participant.identity, participant.name || participant.identity];
    };
    const hearing = {
      humans: speakers.humans,
      current: () => linked() ?? speakers.current(),
    };
    const link = (who: string) => {
      made._roomIO?.setParticipant(who);
      emit('call.link', { who });
    };
    const turns: AgentTurns = agentTurns({
      brain,
      speakers: hearing,
      addressing: addressed,
      emit,
      now,
      time,
      card,
      clip: () => clip,
      agent: (who) => isAgent(joined?.remoteParticipants.get(who)?.attributes),
      flush: FlushSentinel,
      composed: (text, done) => composed(text, done),
    });

    // Turns with other agents (peer.ts): a reply's text goes out as the brain
    // finishes it, `end` once it has played; the other answers the text at
    // once and holds its audio for that `end`.
    /** Agents that have sent a turn: their speech is never transcribed into turns. */
    const peers = new Set<string>();
    let manual = false;
    let leaving = false;
    let doneSent = false;
    /** Texts sent, and the number of the last text the other sent. */
    let sent = 0;
    let got = 0;
    /** This reply's text has gone out; its `end` is still to come. */
    let textSent = false;
    /** The other agent's text has come and its `end` hasn't: it is speaking. */
    let peerSpeaking = false;
    /** An answer whose audio waits for the other's `end`: when its thinking began, and what lets it play. */
    let holding:
      | {
          readonly since: number;
          readonly timer: Timer;
          readonly open: Promise<void>;
          readonly release: () => void;
        }
      | undefined;
    /** A text that answers what the agent is still playing: answered once it has played. */
    let after:
      | { readonly who: string; readonly name: string; readonly text: string }
      | undefined;
    /** A text a collision set aside for this agent's own reply: answered if that reply is cut off. */
    let kept:
      | { readonly who: string; readonly name: string; readonly text: string }
      | undefined;
    /** Wall ms the agent began waiting in silence for its answer, for the turn span. */
    let peerAt: number | undefined;
    /** How long the answer's thinking ran while the other still spoke. */
    let aheadMs: number | undefined;
    let userMetrics: Measured | undefined;
    let collision: string | undefined;
    /** Wall ms the agent last started speaking: a peer turn's end-to-end, which LiveKit doesn't measure for a reply it was handed. */
    let speakingAt: number | undefined;
    made.on(voice.AgentSessionEventTypes.AgentStateChanged, ({ newState }) => {
      if (newState === 'speaking') speakingAt = Date.now();
    });
    // A recorded call has Macro's transcription agent (a LiveKit agent) and
    // recorder in the room: they never talk, so they never keep turns off data.
    const others = (): readonly Other[] =>
      [...(joined?.remoteParticipants.values() ?? [])].map((participant) => ({
        identity: participant.identity,
        agent: isAgent(participant.attributes),
        service:
          participant.kind === ParticipantKind.AGENT ||
          participant.kind === ParticipantKind.EGRESS,
      }));
    const agentsOnly = () => {
      const here = talking(others());
      return here.length > 0 && here.every(({ agent }) => agent);
    };
    /** Manual turns while every other participant is an agent that sends its turns; LiveKit's own otherwise. */
    const retune = () => {
      const want = peerTurns(others(), peers);
      if (want === manual) return;
      manual = want;
      made.updateOptions({
        turnHandling: { turnDetection: want ? 'manual' : 'vad' },
      });
      emit('peer.turns', { on: want });
      if (!want) release('off');
    };
    const publish = async (
      payload: Uint8Array,
      sentWhat: Record<string, unknown>
    ): Promise<void> => {
      const local = joined?.localParticipant;
      if (local === undefined || !others().some(({ agent }) => agent)) return;
      try {
        await local.publishData(payload, { reliable: true, topic: peerTopic });
        emit('peer.sent', sentWhat);
      } catch (error) {
        emit('peer.error', { error: String(error) });
      }
    };
    const sendText = (text: string) => {
      if (textSent || text.trim() === '') return;
      sent += 1;
      textSent = true;
      if (leaving) doneSent = true;
      void publish(encodeText({ n: sent, heard: got, text, done: leaving }), {
        type: 'text',
        n: sent,
        chars: text.length,
        done: leaving,
      });
    };
    /** The brain finished a reply: the other can start on its answer while this one plays. */
    const composed = (text: string, done: boolean) => {
      // A goodbye before hang_up says so with its text: the other leaves after it without answering.
      if (done) leaving = true;
      if (manual) sendText(text);
    };
    /** Lets a held answer play: the other's `end` came, it left, or it never came in time. */
    const release = (why: string) => {
      if (holding === undefined) return;
      clearTimeout(holding.timer);
      aheadMs = Date.now() - holding.since;
      holding.release();
      holding = undefined;
      peerAt = Date.now();
      emit('peer.release', { why, aheadMs });
    };
    /** Answers another agent's text, holding the audio while it still speaks. */
    const answer = async (who: string, name: string, text: string) => {
      if (!(await turns.peer(who, name, text))) return;
      // An answer held before (one a collision cut off) waits no more.
      if (holding !== undefined) {
        clearTimeout(holding.timer);
        holding.release();
        holding = undefined;
      }
      if (peerSpeaking) {
        const { promise, resolve } = Promise.withResolvers<void>();
        holding = {
          since: Date.now(),
          timer: setTimeout(() => release('timeout'), mostHoldMs),
          open: promise,
          release: resolve,
        };
      } else {
        peerAt = Date.now();
        aheadMs = undefined;
      }
      link(who);
      made.clearUserTurn();
      // The other agent's voice is never a barge-in: turns between agents go by data.
      made.generateReply({ userInput: text, allowInterruptions: false });
    };
    const busy = () =>
      made.agentState === 'speaking' || made.agentState === 'thinking';
    /** Done with the call, with nothing more to say. */
    const sayDone = () => {
      doneSent = true;
      return publish(encodeEnd(sent, true), {
        type: 'end',
        n: sent,
        done: true,
      });
    };
    const own = () => ({
      sent,
      thinking: holding !== undefined || made.agentState === 'thinking',
      speaking: textSent || made.agentState === 'speaking',
    });
    const fromPeer = async (who: string, name: string, payload: Uint8Array) => {
      const turn = decodeTurn(payload);
      if (turn === undefined) return;
      if (!peers.has(who)) {
        peers.add(who);
        closeEar(who);
      }
      retune();
      if (turn.type === 'end') {
        peerSpeaking = false;
        emit('peer.end', { who, n: turn.n, done: turn.done === true });
        release('end');
        // Done with the call: the last word was theirs, and nobody else is left to talk to.
        if (turn.done === true && talking(others()).length <= 1) peerDone();
        return;
      }
      got = turn.n;
      peerSpeaking = true;
      const me = joined?.localParticipant?.identity ?? '';
      const step = onText(me, who, turn, own());
      emit('peer.turn', {
        who,
        n: turn.n,
        chars: turn.text.length,
        done: turn.done === true,
        step,
      });
      if (step === 'keep') {
        // The other gives way to this reply; should it be cut off after all, nobody answers but this agent.
        kept = { who, name, text: turn.text };
        return;
      }
      if (step === 'none') return;
      if (step === 'after') {
        after = { who, name, text: turn.text };
        return;
      }
      if (step === 'yield') {
        await made.interrupt({ force: true }).await.catch(() => undefined);
        collision = 'yield';
      }
      await answer(who, name, turn.text);
    };
    /** One span per answered turn, under the session's trace: where its time went. */
    const turnSpan = (agentMetrics: Measured, interrupted: boolean) => {
      const source = peerAt === undefined ? 'speech' : 'peer';
      const stopped = userMetrics?.stoppedSpeakingAt;
      const start =
        peerAt ??
        (stopped === undefined ? undefined : Math.round(stopped * 1000));
      const measured = turnTimes(
        source === 'peer' ? undefined : userMetrics,
        agentMetrics
      );
      const times =
        peerAt !== undefined && speakingAt !== undefined && speakingAt >= peerAt
          ? { ...measured, e2e: speakingAt - peerAt }
          : measured;
      const fields = Object.fromEntries(
        Object.entries({
          'call.turn.source': source,
          'call.turn.interrupted': interrupted,
          'call.turn.collision': collision,
          'call.turn.e2e_ms': times.e2e,
          'call.turn.ahead_ms': source === 'peer' ? aheadMs : undefined,
          'call.turn.transcription_ms': times.transcription,
          'call.turn.end_of_turn_ms': times.endOfTurn,
          'call.turn.ttft_ms': times.ttft,
          'call.turn.tts_ttfb_ms': times.ttsTtfb,
        }).filter(([, value]) => value !== undefined)
      );
      peerAt = undefined;
      aheadMs = undefined;
      userMetrics = undefined;
      collision = undefined;
      if (start === undefined) return;
      emit('turn.times', { source, ...times });
      const open = () =>
        Telemetry.span('call.turn', { startTime: start, attributes: fields });
      const parent = made.rootSpanContext;
      (parent === undefined ? open() : otelContext.with(parent, open)).end();
    };
    made.on(voice.AgentSessionEventTypes.ConversationItemAdded, ({ item }) => {
      if (item.type !== 'message') return;
      if (item.role === 'user') {
        userMetrics = item.metrics;
        return;
      }
      if (item.role !== 'assistant') return;
      turnSpan(item.metrics, item.interrupted);
      // A line whose text hasn't gone out yet goes out as it ends.
      if (!item.interrupted) sendText(item.textContent ?? '');
      if (textSent) {
        textSent = false;
        void publish(encodeEnd(sent, leaving), {
          type: 'end',
          n: sent,
          done: leaving,
        });
      }
      const next = answerNext(after, kept, item.interrupted);
      after = undefined;
      kept = undefined;
      if (next !== undefined)
        void answer(next.who, next.name, next.text).catch((error: unknown) =>
          emit('peer.error', { error: String(error) })
        );
    });

    /** Someone else said something to the agent: the session turns to them and answers. */
    const turnTo = async (who: string, name: string, text: string) => {
      if (!(await turns.overheard(who, name, text))) return;
      link(who);
      made.clearUserTurn();
      made.generateReply({ userInput: text });
    };
    const ears = new Map<string, Ear | 'opening' | 'failed'>();
    const openEar = async (who: string, name: string) => {
      ears.set(who, 'opening');
      try {
        const listener = await makeSession({ voice: false });
        const input = new FedInput();
        listener.input.audio = input;
        listener.on(voice.AgentSessionEventTypes.Error, ({ error }) =>
          emit('ear.error', {
            who,
            error: error instanceof Error ? error.message : error.error.message,
          })
        );
        await listener.start({
          agent: new EarAgent(
            (text) =>
              void turnTo(who, name, text).catch((error: unknown) =>
                emit('ear.error', { who, error: String(error) })
              )
          ),
        });
        const ear: Ear = {
          push: (frame) => input.push(frame, inRate),
          close: () => listener.close(),
        };
        // Gone while it opened.
        if (ears.get(who) !== 'opening')
          return void ear.close().catch(() => undefined);
        ears.set(who, ear);
        emit('ear.open', { who });
      } catch (error) {
        ears.set(who, 'failed');
        emit('ear.error', { who, error: String(error) });
      }
    };
    const closeEar = (who: string) => {
      const ear = ears.get(who);
      ears.delete(who);
      if (typeof ear === 'object') void ear.close().catch(() => undefined);
    };

    const agent = new VoiceAgent(turns, () => holding?.open);
    return {
      start: (room) => {
        joined = room;
        room.on('dataReceived', (payload, participant, _kind, topic) => {
          if (
            topic !== peerTopic ||
            participant === undefined ||
            !isAgent(participant.attributes)
          )
            return;
          void fromPeer(
            participant.identity,
            participant.name || participant.identity,
            payload
          ).catch((error: unknown) =>
            emit('peer.error', { error: String(error) })
          );
        });
        room.on('participantConnected', retune);
        room.on('participantDisconnected', retune);
        return made.start({
          agent,
          room,
          // No text from the room, and the agent leaves on its own timer, not LiveKit's.
          inputOptions: { textEnabled: false, closeOnDisconnect: false },
          outputOptions: rate === undefined ? {} : { audioSampleRate: rate },
        });
      },
      hear: (who, name, frame) => {
        // An agent's turns come by data; its voice is only heard as sound.
        if (peers.has(who)) return;
        const ear = ears.get(who);
        if (typeof ear === 'object') return ear.push(frame);
        if (ear === undefined && speakers.humans() >= 2)
          void openEar(who, name);
      },
      gone: (who) => {
        closeEar(who);
        if (linked()?.[0] !== who) return;
        // The person it was talking with left: hear someone who's still here.
        const next = [...(joined?.remoteParticipants.values() ?? [])].find(
          (participant) =>
            participant.identity !== who &&
            participant.kind !== ParticipantKind.AGENT
        );
        if (next !== undefined) link(next.identity);
      },
      say: (line, options) => {
        // A fixed line's text is known before it plays: another agent hears it
        // by data from its first word, never by listening, and thinks ahead.
        if (agentsOnly()) sendText(line);
        return made.say(line, { ...options }).waitForPlayout();
      },
      interrupt: () => {
        void made.interrupt({ force: true }).await.catch(() => undefined);
      },
      busy,
      agentsOnly,
      bye: () => {
        leaving = true;
        // Nothing left to say: tell them now, or the goodbye's own turn carries it.
        if (!busy() && !doneSent) void sayDone();
      },
      close: async () => {
        if (leaving && !doneSent) await sayDone();
        for (const who of [...ears.keys()]) closeEar(who);
        await made.close();
      },
    };
  };

  return {
    session,
    room: (room, emit, handlers) =>
      observeRoom({ feed: roomFeed(room), emit, handlers, now: time.now }),
    replaySession: async ({ brain, emit, now }) => {
      const made = await makeSession({ voice: false });
      logSession(made, voice.AgentSessionEventTypes, emit);
      const input = new FedInput();
      made.input.audio = input;
      await made.start({
        agent: new VoiceAgent(
          agentTurns({
            brain,
            speakers: replaySpeakers,
            addressing: addressing({ name }),
            emit,
            now,
            time,
            flush: FlushSentinel,
          })
        ),
      });
      return {
        push: (frame, rate) => input.push(frame, rate),
        close: () => made.close(),
      };
    },
    dispose: () => dispose(),
  };
};
