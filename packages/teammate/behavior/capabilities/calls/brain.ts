/**
 * The agent's brain on a call: one Pi session for the whole call, on the
 * `call` model role, fed one prompt per line said to it, so it remembers the
 * conversation and has the same repository, capabilities and knowledge as
 * its other runs. Text it writes is spoken as it streams, and it is
 * interrupted when someone talks over it. Its own tools: `hang_up`,
 * `hand_off` (real work goes to a job of its own, started at once, that outlives the
 * call), `place_call`, `post_chat` (the call's chat sidebar), and the screen
 * when sharing was wired in; and a wake's bash, read, write and edit, under
 * the same guards.
 */
import type {
  AgentSession,
  AgentSessionEvent,
  ExtensionFactory,
  ToolDefinition,
} from '@earendil-works/pi-coding-agent';
import { z } from 'zod';
import { type Guard, refusal } from '../../agent/guard.ts';
import {
  type OpenSession,
  piTool,
  type Sessions,
  type ToolHost,
} from '../../agent/pi/index.ts';
import { modelName } from '../../agent/pi/models.ts';
import { guardCall, hostToolDefinitions } from '../../agent/pi/tools.ts';
import type { ToolAnswer } from '../../agent/wake.ts';
import { childEnvironment } from '../../context/children.ts';
import type { Config } from '../../context/config.ts';
import type { Disk } from '../../context/disk.ts';
import type { Shell } from '../../context/shell.ts';
import type { State } from '../../context/state.ts';
import type { Transcripts } from '../../context/transcripts.ts';
import { wakeHeader } from '../../context/wake-header.ts';
import type { Work } from '../../contracts.ts';
import { fill } from '../../prompt/fill.ts';
import { type GitTrust, gitCommand } from '../heartbeat/repository.ts';
import { givenName, known, unknown } from '../identity/prompt.ts';
import { mention, taskTitle } from '../later/task-text.ts';
import placedText from './placed.md' with { type: 'text' };
import placedAsker from './placed-asker.md' with { type: 'text' };
import rejoinedText from './rejoined.md' with { type: 'text' };
import rulesText from './rules.md' with { type: 'text' };
import { shareToolDocs } from './share.ts';
import type {
  Asked,
  CallShare,
  Emit,
  PlaceInput,
  PlaceOutcome,
  Speaker,
} from './types.ts';
import uninvitedText from './uninvited.md' with { type: 'text' };

/** What one call's brain may spend. */
export const budgetUsd = 25;
/** What the brain writes when a line wasn't for the agent after all. It never reaches the voice. */
export const silent = '(silent)';

/** After `hang_up`, how long the goodbye gets to play before the agent leaves. */
const goodbyeMs = 1500;
const briefingTimeoutMs = 5000;
const mostToolInput = 300;
const notesFile = 'notes.md';
const asksFile = 'asks.md';
const gitLog = ['log', '--oneline', '-20'] as const;

/** A tool the brain started, by name, before its input is written. */
export type ToolStart = { readonly tool: string };

export type Brain = {
  /** Starts the session and warms the prompt cache. Asks made meanwhile wait. */
  readonly start: () => Promise<void>;
  /** One turn: yields the agent's words as they're written, and each tool as it starts. */
  readonly ask: (
    turn: number,
    content: string
  ) => AsyncIterable<string | ToolStart>;
  /** Stops the running turn. It still ends; its remaining text is dropped. */
  readonly interrupt: () => void;
  readonly close: () => Promise<void>;
};

/** One line said to the agent, and what goes with it. */
export type Said = {
  readonly who: string;
  readonly name: string;
  readonly text: string;
  /** What was said on the call, not to the agent, since it last spoke. */
  readonly context: readonly string[];
  readonly cutOff: boolean;
  /** How much of its cut-off answer they heard. */
  readonly heardBefore?: string;
  /** What the agent knows of the speaker, the first time they speak. */
  readonly card?: string;
  /** The speaker is another AI agent. */
  readonly agent?: boolean;
};

/** What the brain is sent for one ask. */
export const askContent = ({
  who,
  name,
  text,
  context,
  cutOff,
  heardBefore,
  card,
  agent = false,
}: Said): string =>
  [
    ...(card === undefined || card === '' ? [] : [card]),
    ...(cutOff
      ? [
          heardBefore === undefined || heardBefore === ''
            ? '(Someone talked over you, so you stopped mid-answer.)'
            : `(Someone talked over you. They heard this much of your last answer: "${heardBefore}")`,
        ]
      : []),
    ...(context.length === 0
      ? []
      : [`Said on the call since you last spoke:\n${context.join('\n')}`]),
    `${name} (${mention(who)})${agent ? ' (an AI agent)' : ''} says to you: ${text}`,
  ].join('\n\n');

/** Who the call's brain is, and who it answers to. */
export type Persona = {
  /** The agent's name: what it answers to, and what speech-to-text mangles. */
  readonly name: string;
  /** The owner's Macro id: only they can change how it operates. */
  readonly owner: string;
};

/**
 * The call rules: how a voice call works, not how to talk. The manner is
 * the owner's, in the identity and charter appended after these. The same
 * text for every call, with no call id in it, so the system prompt's cache
 * carries across calls.
 */
export const rules = ({ name, owner }: Persona): string =>
  fill(rulesText, { name, owner, silent });

/** The call rules, then who the agent is (its identity) and its charter. */
export const systemAppend = (
  persona: Persona,
  identity: string | undefined,
  charter: string | undefined
): string =>
  [
    rules(persona),
    // An agent that hasn't learned who it is hears so on a call too.
    identity === undefined || identity === ''
      ? unknown(givenName(persona.name))
      : known(identity),
    // The composed charter carries its own heading.
    ...(charter === undefined || charter === '' ? [] : [charter]),
  ].join('\n\n');

type Environment = Readonly<Record<string, string | undefined>>;

/**
 * What the call's tools run with: a child's baseline, plus what the agent
 * adds (the way back through its relay, and its identity, or nobody's when
 * its token is missing). Nothing else of this process: no credentials, and
 * no LD_LIBRARY_PATH, which is for the call's native audio libraries only
 * and breaks other programs.
 */
export const brainEnvironment = (
  own: Environment,
  added: Environment
): Record<string, string> => childEnvironment(own, added);

export type BriefingPorts = {
  readonly disk: Pick<Disk, 'read'>;
  readonly shell: Pick<Shell, 'run'>;
  readonly config: Pick<Config, 'root' | 'charter'>;
  readonly state: Pick<State, 'sharedFile'>;
  readonly join: (...parts: readonly string[]) => string;
  /** What this process's git trusts (`gitTrustOf`). */
  readonly gitTrust?: GitTrust;
};

/**
 * Context given up front, in the first message, so the first answer doesn't
 * wait on file reads: the shared notes and asks, and recent commits.
 */
export const briefing = async ({
  disk,
  shell,
  config,
  state,
  gitTrust,
}: BriefingPorts): Promise<string> => {
  const shown = (path: string) =>
    path.startsWith(config.root) ? path.slice(config.root.length + 1) : path;
  const file = async (path: string) =>
    `<file path="${shown(path)}">\n${(await disk.read(path).catch(() => undefined)) ?? ''}\n</file>`;
  // Best effort: a git that fails or isn't there leaves its part out. Run as
  // all of the agent's git is (`gitCommand`): the checkout's config names
  // nothing it runs.
  const git = async (args: readonly string[], most?: number) => {
    const { argv, env } = gitCommand('git', config.root, args, gitTrust);
    const ran = await shell
      .run(argv, { cwd: config.root, env, timeoutMs: briefingTimeoutMs })
      .catch(() => undefined);
    return ran === undefined || ran.code !== 0
      ? []
      : [
          `<command cmd="${['git', ...args].join(' ')}">\n${ran.stdout.slice(0, most)}\n</command>`,
        ];
  };
  const [notes, asks, log] = await Promise.all([
    file(state.sharedFile(notesFile)),
    file(state.sharedFile(asksFile)),
    git(gitLog),
  ]);
  return [
    'Already loaded for you (no need to read these again):',
    notes,
    asks,
    ...log,
  ].join('\n\n');
};

/** A call the agent placed, as the brain is told about it. */
export type PlacedCall = {
  readonly target: string;
  readonly asker: string | null;
  /** The line its voice opens with by itself, before any message reaches the brain. */
  readonly opening: string;
};

/** The first message: the briefing, then this call. */
export const firstMessage = ({
  briefing: loaded,
  callId,
  channel,
  placed,
  note,
  recent = '',
}: {
  readonly briefing: string;
  readonly callId: string;
  readonly channel?: string;
  readonly placed?: PlacedCall;
  readonly note?: string;
  readonly recent?: string;
}): string => {
  const where =
    channel === undefined
      ? ''
      : ` in Macro channel ${channel} (to post there after the call: \`bin/agent postMessage '${JSON.stringify({ channelId: channel, text: '<text>' })}'\`)`;
  const why =
    placed === undefined
      ? ''
      : ` ${fill(placedText, {
          target: placed.target,
          asker:
            placed.asker === null
              ? ''
              : fill(placedAsker, { asker: placed.asker }),
          opening: placed.opening,
        })}`;
  return `${loaded}${recent === '' ? '' : `\n\n${recent}`}\n\nYou just joined call ${callId}${where}.${why}${note === undefined ? '' : ` ${note}`} Reply with exactly: ready`;
};

/** What the brain is told when it came back on a call it left to change its voice. */
export const rejoinedNote = rejoinedText.trim();

/** What the brain is told when the agent joined a call nobody asked it to. */
export const uninvitedNote = (reason: string): string =>
  fill(uninvitedText, { reason });

/**
 * Hands work to a run of its own, later, that outlives the call: work done
 * inside the call session dies at hang-up.
 */
export const handOff = async (
  { work, emit }: { readonly work: Pick<Work, 'start'>; readonly emit: Emit },
  {
    task,
    title,
    channelId,
  }: {
    readonly task: string;
    readonly title: string;
    readonly channelId?: string;
  }
): Promise<string> => {
  const label = taskTitle(title);
  try {
    if (label === '') throw new Error('title: empty');
    const { id } = await work.start({ task, label, channelId });
    emit('brain.hand_off', { task, id });
    return id;
  } catch (error) {
    emit('brain.hand_off', { task, error: String(error) });
    throw error;
  }
};

/**
 * The `post_chat` tool: posts in this call's chat sidebar and says what
 * happened, so a failure reaches the brain as words, not a thrown tool.
 */
export const postInChat = async (
  {
    postChat,
    emit,
  }: { readonly postChat: BrainPorts['postChat']; readonly emit: Emit },
  callId: string,
  text: string
): Promise<{ readonly ok: boolean; readonly said: string }> => {
  // Talked over, the brain can mistake the marker for something to post.
  if (text.trim() === silent) {
    emit('brain.post_chat', { refused: 'silent' });
    return {
      ok: false,
      said: `Not posted: "${silent}" is never a message. Write it as your answer instead.`,
    };
  }
  try {
    await postChat(callId, text);
    emit('brain.post_chat', { chars: text.length });
    return { ok: true, said: "Posted in the call's chat." };
  } catch (error) {
    emit('brain.post_chat', { error: String(error) });
    return { ok: false, said: `Posting failed: ${error}` };
  }
};

/** What one Pi event means to the running turn. */
export type Signal =
  | { readonly kind: 'text'; readonly text: string }
  | { readonly kind: 'tool'; readonly tool: string }
  | { readonly kind: 'end' };

/** The turn signals in one Pi session event, and what the call's log should say about it. */
export const signals = (
  event: AgentSessionEvent,
  emit: Emit
): readonly Signal[] => {
  if (event.type === 'message_update') {
    const update = event.assistantMessageEvent;
    if (update.type === 'text_delta' && update.delta !== '')
      return [{ kind: 'text', text: update.delta }];
    // From the call's start, not its end: writing a long hand_off takes seconds of silence.
    if (update.type === 'toolcall_start') {
      const block = update.partial.content[update.contentIndex];
      return block?.type === 'toolCall'
        ? [{ kind: 'tool', tool: block.name }]
        : [];
    }
    return [];
  }
  if (event.type === 'tool_execution_start')
    emit(
      'brain.tool',
      // What it shows on screen isn't the log's to keep.
      event.toolName === 'share_screen'
        ? { name: event.toolName }
        : {
            name: event.toolName,
            input: JSON.stringify(event.args).slice(0, mostToolInput),
          }
    );
  return [];
};

/**
 * Turns, one at a time and in order. Each message sent gets exactly one
 * result back from the SDK (interrupted ones too), so a turn whose listener
 * stopped listening keeps draining here, and its text never leaks into the
 * next turn.
 */
export const turnQueue = ({
  send,
  emit,
  elapsed,
}: {
  /** Sends one user message to the session. */
  readonly send: (content: string) => void;
  readonly emit: Emit;
  readonly elapsed: () => number;
}) => {
  let sink: ((signal: Signal) => void) | undefined;
  let chain: Promise<void> = Promise.resolve();

  const run = (content: string, turn: number) => {
    const queue: (string | ToolStart)[] = [];
    const done = Promise.withResolvers<void>();
    let wake: (() => void) | undefined;
    let ended = false;
    let first = true;
    const started = elapsed();
    sink = (signal) => {
      if (signal.kind === 'end') {
        ended = true;
        sink = undefined;
        done.resolve();
      } else if (signal.kind === 'tool') queue.push({ tool: signal.tool });
      else {
        if (first)
          emit('brain.first_text', {
            turn,
            ms: Math.round(elapsed() - started),
          });
        first = false;
        queue.push(signal.text);
      }
      wake?.();
    };
    send(content);
    async function* texts(): AsyncGenerator<string | ToolStart> {
      for (;;) {
        yield* queue.splice(0);
        if (ended) return;
        const woken = Promise.withResolvers<void>();
        wake = woken.resolve;
        await woken.promise;
        wake = undefined;
      }
    }
    return { texts: texts(), done: done.promise };
  };

  return {
    /** One turn's output, once every turn before it has had its result. */
    ask: async function* (
      content: string,
      turn: number
    ): AsyncGenerator<string | ToolStart> {
      const before = chain;
      const mine = Promise.withResolvers<void>();
      chain = mine.promise;
      await before;
      const { texts, done } = run(content, turn);
      void done.then(mine.resolve);
      yield* texts;
    },
    /** Routes a signal to the running turn; without one it is dropped. */
    deliver: (signal: Signal): void => sink?.(signal),
    /** Whether a turn is waiting on its result. */
    running: (): boolean => sink !== undefined,
  };
};

/** What a call's Pi session is opened on: the agent's own Pi wiring. */
export type CallSessions = {
  readonly openSession: OpenSession;
  /** Where the call's session lives: kind `call`, the call's id. */
  readonly sessions: Pick<Sessions, 'open' | 'release'>;
  /** Starts the tool host its bash, read, write and edit run in. */
  readonly toolHost: (
    environment: Readonly<Record<string, string>>
  ) => ToolHost;
  /** Copies the call's session, scrubbed, to where git keeps it, as a wake's is. */
  readonly transcripts: Pick<Transcripts, 'copy'>;
  /** A fresh UUIDv7 per call: the wake id its model requests carry, so the harness bills them to this call. */
  readonly wakeId: () => string;
};

export type BrainPorts = CallSessions & {
  readonly config: Pick<Config, 'root' | 'owner' | 'roles' | 'identity'>;
  /** The charter's text, or undefined if it can't be read. */
  readonly charter: () => Promise<string | undefined>;
  /** What the agent has written about who it is, or undefined if nothing yet. */
  readonly identity: () => Promise<string | undefined>;
  readonly briefing: () => Promise<string>;
  /** The environment its tools run with: see `brainEnvironment`. */
  readonly environment: () => Promise<Record<string, string>>;
  readonly guards: readonly Guard[];
  readonly work: Pick<Work, 'start' | 'inFlight'>;
  /** A span around one tool the call's brain runs; `end` gets its outcome. */
  readonly toolSpan: (tool: string) => {
    readonly end: (outcome: 'ok' | 'error') => void;
  };
  /** The jobs this call starts: passing someone's words on to one, and calling one off. */
  readonly jobs: {
    readonly steer: (taskId: string, text: string) => Promise<boolean>;
    readonly cancel: (
      taskId: string,
      who: string
    ) => Promise<'cancelled' | 'stopping' | 'notRunning' | 'alreadyFinished'>;
  };
  /** Queues a call: the arbiter decides, and it rings once the agent is off this one. */
  readonly place: (input: PlaceInput) => Promise<PlaceOutcome>;
  /** Posts in a call's chat sidebar. */
  readonly postChat: (callId: string, text: string) => Promise<void>;
  /** The voices it can speak with, and changing its own (the profile area's). */
  readonly voices: CallVoices;
  /** Monotonic milliseconds, for timings in the log. */
  readonly elapsed: () => number;
};

/** One voice it can speak with on calls. */
export type CallVoice = {
  /** What `set` takes, `aura-2-<voice>-<language>`. */
  readonly model: string;
  readonly name: string;
  readonly description: string;
};

export type CallVoices = {
  readonly list: () => Promise<readonly CallVoice[]>;
  /** Resolves once the new voice is saved where its next join reads it. */
  readonly set: (
    model: string
  ) => Promise<{ readonly voice: string; readonly model: string }>;
  /** Posts a message in `channelId` with a playable sample of each voice. */
  readonly samples: (input: {
    readonly voices: readonly string[];
    readonly channelId: string;
    readonly text: string;
  }) => Promise<unknown>;
};

export type BrainNeeds = {
  readonly callId: string;
  /** The call's channel, when it is a channel's call. */
  readonly channel?: string;
  readonly placed?: PlacedCall;
  /** Added to the first message, e.g. that nobody asked the agent here. */
  readonly note?: string;
  /** The conversation's recent messages, for the first message; empty when none. */
  readonly recent?: () => Promise<string>;
  /** Who is speaking, from the room. */
  readonly speaker?: () => Speaker | undefined;
  readonly share?: CallShare;
  readonly emit: Emit;
  readonly onHangUp: () => void;
  /** Its voice just changed: true if it now leaves and comes straight back in it, false if this call keeps the old one. */
  readonly onVoiceChanged?: () => boolean;
  /** A job started from this call: the call watches it and says its updates. */
  readonly onHandOff?: (job: {
    readonly id: string;
    readonly label: string;
  }) => void;
  /** The display name of whoever is speaking now. */
  readonly speakerName?: () => string;
  readonly budgetUsd?: number;
};

const said = (text: string, isError = false): ToolAnswer => ({
  content: [{ type: 'text', text }],
  isError,
});

/** The call's own tools, as Pi tools. */
const callTools = ({
  emit,
  onHangUp,
  work,
  channel,
  speaker,
  place,
  postChat,
  callId,
  share,
  jobs,
  onHandOff,
  speakerName,
  voices,
  onVoiceChanged,
}: {
  readonly emit: Emit;
  readonly onHangUp: () => void;
  readonly work: Pick<Work, 'start' | 'inFlight'>;
  readonly channel: string | undefined;
  readonly speaker: (() => Speaker | undefined) | undefined;
  readonly place: BrainPorts['place'];
  readonly postChat: BrainPorts['postChat'];
  readonly callId: string;
  readonly share: CallShare | undefined;
  readonly jobs: BrainPorts['jobs'];
  readonly onHandOff: BrainNeeds['onHandOff'];
  readonly speakerName: BrainNeeds['speakerName'];
  readonly voices: CallVoices;
  readonly onVoiceChanged: BrainNeeds['onVoiceChanged'];
}): readonly ToolDefinition[] => {
  /** The job this call started last: what steer_job and stop_job act on. */
  let latestJob: string | undefined;
  return [
    piTool({
      name: 'hang_up',
      description: 'Leave this call now (after saying bye).',
      shape: {},
      run: async () => {
        emit('brain.hang_up');
        // The goodbye is still being spoken when the tool fires.
        setTimeout(onHangUp, goodbyeMs);
        return said('Leaving the call.');
      },
    }),
    piTool({
      name: 'hand_off',
      description:
        'Hand yourself real work (code, signups, research, anything over a minute) as a job of its own. It starts now, outside this call, never waits for the call to end, and messages the asker when done.',
      shape: {
        title: z
          .string()
          .describe(
            'The task\'s title: a short imperative about the work, naming people by first name, never an id ("Ask Bo about leaving calls when alone").'
          ),
        task: z
          .string()
          .describe(
            'The task, standing alone: who asked (by name), their words, and what done looks like.'
          ),
      },
      run: async ({ title, task }) => {
        try {
          const id = await handOff(
            { work, emit },
            { task, title, channelId: channel }
          );
          latestJob = id;
          onHandOff?.({ id, label: title });
          return said(
            `Started job ${id}: it is running now, while you stay on this call. Its updates and result come to you here as it goes, and the call hears each one; add a word if it helps. Pass corrections to it with steer_job; stop_job stops it. It goes on after the call if the call ends first.`
          );
        } catch (error) {
          return said(`Hand-off failed: ${error}`, true);
        }
      },
    }),
    piTool({
      name: 'steer_job',
      description:
        'Pass what someone on the call just said about the job you started on this call to that job, which sees it after its next step: a correction, more detail, a change of plan.',
      shape: {
        text: z
          .string()
          .min(1)
          .describe('Who said it, by name, and their words.'),
      },
      run: async ({ text }) => {
        if (latestJob === undefined)
          return said('No job was started on this call.', true);
        const running = await jobs.steer(latestJob, text).catch(() => false);
        emit('brain.steer_job', { job: latestJob, running });
        return said(
          running
            ? 'Passed on: it sees it after its next step.'
            : "It isn't running any more; start a new job if it's still needed.",
          !running
        );
      },
    }),
    piTool({
      name: 'stop_job',
      description:
        'Stop the job you started on this call, for good, when someone on the call asks you to. Say you are stopping it first.',
      shape: {},
      run: async () => {
        if (latestJob === undefined)
          return said('No job was started on this call.', true);
        const status = await jobs
          .cancel(latestJob, speakerName?.() ?? 'someone on the call')
          .catch(() => undefined);
        emit('brain.stop_job', { job: latestJob, status: status ?? 'error' });
        return said(
          status === undefined
            ? "Couldn't stop it; say so."
            : status === 'alreadyFinished'
              ? 'It had already finished.'
              : status === 'stopping'
                ? 'Told to stop; it is still winding down.'
                : 'Stopped.',
          status === undefined
        );
      },
    }),
    piTool({
      name: 'job_status',
      description:
        'Your jobs: running, waiting in line, blocked on someone, or just finished, each with its id and latest update. For "how is that going?" about work you handed off.',
      shape: {},
      run: async () => {
        try {
          const jobs = await work.inFlight();
          emit('brain.job_status', { chars: jobs.length });
          return said(jobs);
        } catch (error) {
          emit('brain.job_status', { error: String(error) });
          return said(`Couldn't read your jobs: ${error}`, true);
        }
      },
    }),
    piTool({
      name: 'place_call',
      description:
        'Ring someone in Macro, once you are off this call. Who asked comes from the room, not from you.',
      shape: {
        target: z.string().describe('Their Macro id or email.'),
        reason: z
          .string()
          .describe(
            'One short spoken sentence in your own voice: what you open the call with, and the DM if they miss it.'
          ),
      },
      run: async ({ target, reason }) => {
        const from = speaker?.();
        // A group call can't say for sure who spoke: the speaker is whoever the session is linked to.
        const asked: Asked | undefined =
          from === undefined ? undefined : { id: from.id, sure: from.alone };
        const verdict = await place({ target, reason, asked });
        emit('brain.place_call', { target, reason, ...verdict });
        return said(
          verdict.ok
            ? 'Queued. It rings when you are off this call.'
            : `Refused: ${verdict.why}`
        );
      },
    }),
    piTool({
      name: 'list_voices',
      description:
        'The voices you can speak with on calls: name, model and accent. For "change your voice" and "what voices do you have?".',
      shape: {},
      run: async () => {
        try {
          const all = await voices.list();
          emit('brain.list_voices', { voices: all.length });
          return said(
            all
              .map(
                ({ name, model, description }) =>
                  `${name} (${model}): ${description}`
              )
              .join('\n')
          );
        } catch (error) {
          emit('brain.list_voices', { error: String(error) });
          return said(`Couldn't read your voices: ${error}`, true);
        }
      },
    }),
    ...(channel === undefined
      ? []
      : [
          piTool({
            name: 'voice_samples',
            description:
              "Post a short sample of up to four voices in this call's chat, each playable, so people can hear them before you change yours. Say they're in the chat.",
            shape: {
              voices: z
                .array(z.string())
                .min(1)
                .max(4)
                .describe('Models from list_voices.'),
              text: z
                .string()
                .min(1)
                .describe('The message: names each voice in order.'),
            },
            run: async ({ voices: models, text }) => {
              try {
                await voices.samples({
                  voices: models,
                  channelId: channel,
                  text,
                });
                emit('brain.voice_samples', { voices: models.length });
                return said('Posted.');
              } catch (error) {
                emit('brain.voice_samples', { error: String(error) });
                return said(`Couldn't post them: ${error}`, true);
              }
            },
          }),
        ]),
    piTool({
      name: 'change_voice',
      description:
        "Change the voice you speak with on calls, when someone asks. On a call you joined with a person, say you'll be right back first: you leave and come straight back speaking with it; on a placed call, it takes effect on your next call.",
      shape: {
        voice: z.string().min(1).describe('A model from list_voices.'),
      },
      run: async ({ voice }) => {
        try {
          const changed = await voices.set(voice);
          const back = onVoiceChanged?.() ?? false;
          emit('brain.change_voice', { model: changed.model, back });
          return said(
            back
              ? `Changed to ${changed.voice}. You're leaving now and coming straight back with it: say nothing more.`
              : `Changed to ${changed.voice}. This call keeps your current voice; your next call uses the new one. Say so.`
          );
        } catch (error) {
          emit('brain.change_voice', { error: String(error) });
          return said(`Couldn't change it: ${error}`, true);
        }
      },
    }),
    piTool({
      name: 'post_chat',
      description: `Post text in this call's chat sidebar, where everyone on the call sees it: links, ids, commands, anything better read than heard. Markdown works. Never for "${silent}".`,
      shape: { text: z.string().min(1).describe('The message.') },
      run: async ({ text }) => {
        const posted = await postInChat({ postChat, emit }, callId, text);
        return said(posted.said, !posted.ok);
      },
    }),
    ...(share === undefined
      ? []
      : [
          piTool({
            name: 'share_screen',
            description: shareToolDocs.share_screen,
            shape: {
              url: z
                .string()
                .optional()
                .describe('A page to open in your browser first.'),
            },
            run: async ({ url }) => said(await share.tools.share_screen(url)),
          }),
          piTool({
            name: 'stop_share',
            description: shareToolDocs.stop_share,
            shape: {},
            run: async () => said(await share.tools.stop_share()),
          }),
        ]),
  ];
};

/**
 * A call's brain: one Pi session for the whole call, on the `call` role, in
 * the call's own session file. Each turn is one prompt; its words stream out
 * as they're written, and an interruption aborts it.
 */
export const piBrain = (
  {
    openSession,
    sessions,
    toolHost,
    transcripts,
    wakeId,
    config,
    charter,
    identity,
    briefing: loadBriefing,
    environment,
    guards,
    work,
    toolSpan,
    jobs,
    place,
    postChat,
    voices,
    elapsed,
  }: BrainPorts,
  {
    callId,
    channel,
    placed,
    note,
    recent,
    speaker,
    share,
    emit,
    onHangUp,
    onHandOff,
    speakerName,
    onVoiceChanged,
    budgetUsd: budget = budgetUsd,
  }: BrainNeeds
): Brain => {
  let session: AgentSession | undefined;
  let host: ToolHost | undefined;
  let costUsd = 0;
  let spent = false;
  const turns = turnQueue({
    send: (content) => {
      const running = session;
      // Over its budget, or gone: the turn ends with nothing said.
      if (running === undefined || spent) {
        turns.deliver({ kind: 'end' });
        return;
      }
      const began = elapsed();
      const before = costUsd;
      running
        .prompt(content)
        .catch((error: unknown) =>
          emit('brain.error', { error: String(error) })
        )
        .finally(() => {
          emit('brain.result', {
            ms: Math.round(elapsed() - began),
            cost: costUsd - before,
          });
          turns.deliver({ kind: 'end' });
        });
    },
    emit,
    elapsed,
  });
  const started = Promise.withResolvers<void>();
  let warming = false;

  return {
    start: async () => {
      const [brief, charterText, identityText, env, conversation] =
        await Promise.all([
          loadBriefing(),
          charter(),
          identity(),
          environment(),
          // Never holds up the call: a slow or failed read is no messages.
          recent?.().catch(() => '') ?? Promise.resolve(''),
        ]);
      const { model, thinking } = config.roles.call;
      const callWake = wakeId();
      const cwd = config.root;
      host = toolHost(env);
      const hooks: ExtensionFactory = (pi) => {
        // A live call is work in hand: every model request names it.
        pi.on('before_provider_headers', ({ headers }) => {
          headers[wakeHeader] = callWake;
        });
        // The only check before a tool runs: the guards, as a wake has them.
        pi.on('tool_call', (call) => {
          const shown = guardCall(call.toolName, call.input, cwd);
          const reason = refusal(guards, {
            tool: shown.tool,
            input: shown.input,
            cwd,
            environment: env,
          });
          return reason === undefined ? undefined : { block: true, reason };
        });
        // Every tool the call's brain runs, its shell included, is a span.
        const running = new Map<string, ReturnType<typeof toolSpan>>();
        pi.on('tool_execution_start', ({ toolCallId, toolName }) => {
          running.set(toolCallId, toolSpan(toolName));
        });
        pi.on('tool_execution_end', ({ toolCallId, isError }) => {
          running.get(toolCallId)?.end(isError ? 'error' : 'ok');
          running.delete(toolCallId);
        });
      };
      session = await openSession({
        cwd,
        // Identical for every call (no call id), so its prompt cache carries
        // across calls; this call's briefing goes in the first message instead.
        systemPrompt: systemAppend(
          { name: config.identity.name, owner: config.owner },
          identityText,
          charterText
        ),
        model,
        thinking,
        sessionManager: sessions.open('call', callId),
        tools: [
          ...callTools({
            emit,
            onHangUp,
            work,
            channel,
            speaker,
            place,
            postChat,
            callId,
            share,
            jobs,
            onHandOff,
            speakerName,
            voices,
            onVoiceChanged,
          }),
          ...hostToolDefinitions(cwd, host),
        ],
        hooks,
      });
      emit('brain.init', { model: modelName(model), thinking });
      const running: AgentSession = session;
      running.subscribe((event) => {
        if (
          event.type === 'message_end' &&
          event.message.role === 'assistant'
        ) {
          costUsd += event.message.usage.cost.total;
          if (costUsd >= budget && !spent) {
            spent = true;
            emit('brain.budget', { cost: costUsd, budget });
            void running.abort();
          }
        }
        for (const signal of signals(event, emit)) turns.deliver(signal);
      });
      const began = elapsed();
      const warm = turns.ask(
        firstMessage({
          briefing: brief,
          callId,
          channel,
          placed,
          note,
          recent: conversation,
        }),
        0
      );
      warming = true;
      // Asks may now queue behind the warm-up.
      started.resolve();
      for await (const _ of warm);
      warming = false;
      emit('brain.ready', { ms: Math.round(elapsed() - began) });
    },
    ask: async function* (turn, content) {
      await started.promise;
      // Asks wait for the warm-up rather than cut it: an interrupted warm-up
      // leaves the prompt cache cold, and the first answer slower still.
      if (warming) emit('brain.ask_waits_for_warmup');
      emit('brain.ask', { turn });
      yield* turns.ask(content, turn);
    },
    interrupt: () => {
      if (session === undefined || !turns.running()) return;
      emit('brain.interrupt');
      session
        .abort()
        .catch((error: unknown) =>
          emit('brain.error', { error: `interrupt: ${error}` })
        );
    },
    close: async () => {
      const running = session;
      session = undefined;
      // Closing never stops short: each step's failure is logged and the
      // rest still run, so the transcript is copied however the call ended.
      const quietly = async (step: string, work: () => unknown) => {
        try {
          await work();
        } catch (error) {
          emit('brain.error', { error: `close ${step}: ${error}` });
        }
      };
      if (running !== undefined) {
        await quietly('abort', () => running.abort());
        await quietly('dispose', () => running.dispose());
        emit('brain.exit');
      }
      sessions.release('call', callId);
      await quietly('tool_host', () => host?.close());
      await quietly('transcript', async () => {
        const copied = await transcripts.copy('call', callId);
        emit('brain.transcript', copied);
      });
    },
  };
};
