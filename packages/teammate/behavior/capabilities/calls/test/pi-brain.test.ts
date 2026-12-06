import 'temporal-polyfill/global';
import { afterEach, beforeEach, expect, test } from 'bun:test';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  type FauxResponseStep,
  fauxAssistantMessage,
  fauxProvider,
  fauxToolCall,
} from '@earendil-works/pi-ai/providers/faux';
import type { Guard } from '../../../agent/guard.ts';
import { roles } from '../../../agent/roles.ts';
import { emptyRuntime, piSessions } from '../../../context/pi.ts';
import { sessionFiles } from '../../../context/sessions.ts';
import { startToolHost } from '../../../context/tool-host/index.ts';
import { transcripts } from '../../../context/transcripts.ts';
import { wakeHeader } from '../../../context/wake-header.ts';
import { piBrain, type ToolStart } from '../brain.ts';

const callWake = '0190e3b0-0000-7000-8000-00000000ca11';
const callId = '0190e3b0-0000-7000-8000-0000000000a1';
const owner = 'macro|owner@example.com';
/** A secret the teammate holds, which no committed transcript may keep. */
const secret = 'mak_held_secret_0123456789';

let root = '';
beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), 'call-brain-'));
});
afterEach(() => {
  rmSync(root, { recursive: true, force: true });
});

/** A call's brain on Pi's fake provider, with the call role on `anthropic/claude-call`. */
const rig = async ({
  guards = [],
  costPerAnswer = 0,
  budgetUsd,
  backOnVoice = true,
}: {
  readonly guards?: readonly Guard[];
  /** What the call answers when the voice changes: whether it comes straight back with it. */
  readonly backOnVoice?: boolean;
  /** What each of the model's answers costs, in USD. */
  readonly costPerAnswer?: number;
  readonly budgetUsd?: number;
} = {}) => {
  const toolSpans: { tool: string; outcome: string }[] = [];
  const jobCalls: (readonly string[])[] = [];
  const handedOff: { readonly id: string; readonly label: string }[] = [];
  const voiceCalls: (readonly unknown[])[] = [];
  const runtime = await emptyRuntime();
  const faux = fauxProvider({
    provider: 'anthropic',
    models: [{ id: 'claude-call', reasoning: true }],
  });
  runtime.registerNativeProvider(faux.provider);
  const sessions = sessionFiles({
    directory: join(root, 'sessions'),
    cwd: root,
    join,
    now: () => Temporal.Now.instant().toString(),
  });
  const open = piSessions({
    runtime: async () => runtime,
    agentDirectory: join(root, 'pi'),
    skills: [],
    time: {
      now: () => Temporal.Instant.from('2026-12-03T17:04:00Z'),
      ownerZone: async () => undefined,
      askOwner: true,
    },
  });
  const copies = transcripts({
    live: sessions.file,
    committedDirectory: join(root, 'state', 'private', 'sessions'),
    blobDirectory: join(root, 'state', 'log', 'blobs'),
    secrets: async () => [{ name: 'MACRO_API_KEY', value: secret }],
    join,
  });
  const events: { type: string; data?: Readonly<Record<string, unknown>> }[] =
    [];
  const posted: { callId: string; text: string }[] = [];
  const hungUp: string[] = [];
  const sentHeaders: Record<string, string | null>[] = [];
  const brain = piBrain(
    {
      // Pi's fake provider reports no cost, so each of its answers is given one first.
      openSession: (options) =>
        open({
          ...options,
          hooks: (pi) => {
            pi.on('message_end', ({ message }) =>
              message.role === 'assistant'
                ? {
                    message: {
                      ...message,
                      usage: {
                        ...message.usage,
                        cost: { ...message.usage.cost, total: costPerAnswer },
                      },
                    },
                  }
                : undefined
            );
            options.hooks(pi);
            pi.on('before_provider_headers', ({ headers }) => {
              sentHeaders.push({ ...headers });
            });
          },
        }),
      sessions,
      toolHost: (environment) => startToolHost({ sandbox: [], environment }),
      transcripts: copies,
      wakeId: () => callWake,
      config: {
        root,
        owner,
        roles: roles(
          JSON.stringify({
            call: { model: 'anthropic/claude-call', thinking: 'low' },
          }),
          'config/models.json'
        ),
        identity: { name: 'Agent', email: 'agent@example.com' },
      },
      charter: async () => '# Charter\n\nBe kind.',
      identity: async () => undefined,
      briefing: async () => 'Already loaded for you: nothing.',
      environment: async () => ({ PATH: process.env.PATH ?? '' }),
      guards,
      work: {
        start: async () => ({ id: 'job-1', ack: 'none' }),
        inFlight: async () =>
          'c47d16a3 running: draw the frog (started 2 minutes ago)',
      },
      jobs: {
        steer: async (taskId, text) => {
          jobCalls.push(['steer', taskId, text]);
          return true;
        },
        cancel: async (taskId, who) => {
          jobCalls.push(['cancel', taskId, who]);
          return 'cancelled';
        },
      },
      toolSpan: (tool) => {
        const span = { tool, outcome: '' };
        toolSpans.push(span);
        return {
          end: (outcome) => {
            span.outcome = outcome;
          },
        };
      },
      place: async () => ({ ok: true, rule: 'allowed' }),
      voices: {
        list: async () => [
          {
            model: 'aura-2-thalia-en',
            name: 'Thalia',
            description: 'American, clear and confident',
          },
          {
            model: 'aura-2-draco-en',
            name: 'Draco',
            description: 'British, warm and calm',
          },
        ],
        set: async (model) => {
          voiceCalls.push(['set', model]);
          return { voice: 'Draco', model };
        },
        samples: async (input) => {
          voiceCalls.push(['samples', input]);
          return { messageId: 'm1', voices: input.voices.length };
        },
      },
      postChat: async (call, text) => {
        posted.push({ callId: call, text });
      },
      elapsed: () => performance.now(),
    },
    {
      callId,
      channel: 'channel-1',
      emit: (type, data) => {
        events.push({ type, ...(data === undefined ? {} : { data }) });
      },
      onHangUp: () => hungUp.push(callId),
      onHandOff: (job) => handedOff.push(job),
      onVoiceChanged: () => {
        voiceCalls.push(['changed']);
        return backOnVoice;
      },
      speakerName: () => 'Wolf',
      ...(budgetUsd === undefined ? {} : { budgetUsd }),
    }
  );
  return {
    brain,
    faux,
    toolSpans,
    jobCalls,
    handedOff,
    voiceCalls,
    events,
    posted,
    hungUp,
    sessions,
    copies,
    sentHeaders,
  };
};

const collect = async (turn: AsyncIterable<string | ToolStart>) => {
  const out: (string | ToolStart)[] = [];
  for await (const part of turn) out.push(part);
  return out;
};

test("a call's brain is a Pi session on the call role: the call rules are its system prompt, it warms up first, and an answer streams out", async () => {
  const { brain, faux, events, sessions } = await rig();
  const seen: {
    system?: string;
    time?: string;
    model?: string;
    reasoning?: string;
  }[] = [];
  const answer =
    (text: string): FauxResponseStep =>
    (context, options, _state, model) => {
      const system = context.messages.find(
        (message) => message.role === 'system'
      );
      seen.push({
        system:
          system?.role === 'system'
            ? (system.sections?.preamble ?? undefined)
            : undefined,
        time:
          system?.role === 'system'
            ? (system.sections?.current_time ?? undefined)
            : undefined,
        model: model.id,
        reasoning: options?.reasoning,
      });
      return fauxAssistantMessage(text);
    };
  faux.setResponses([answer('ready'), answer('Hi Sam, how can I help?')]);

  await brain.start();
  const said = await collect(brain.ask(1, 'Sam [u1] says to you: hello'));
  await brain.close();

  expect(said.join('')).toBe('Hi Sam, how can I help?');
  expect(seen.map(({ model, reasoning }) => ({ model, reasoning }))).toEqual([
    { model: 'claude-call', reasoning: 'low' },
    { model: 'claude-call', reasoning: 'low' },
  ]);
  // The call rules, then who it is, then the charter: the same for every call.
  expect(seen[0]?.system).toStartWith(
    'You are Agent, an AI agent, live on a voice call in Macro.'
  );
  expect(seen[0]?.system).toContain('Be kind.');
  expect(seen[0]?.system).not.toContain(callId);
  // What time it is, as every session is told.
  expect(seen[1]?.time).toContain(
    'It is Thursday, December 3, 2026 at 5:04 PM UTC.'
  );
  expect(events.map(({ type }) => type)).toContain('brain.ready');
  expect(existsSync(sessions.file('call', callId))).toBe(true);
});

test("every model request of a call names the call's own wake, so the harness lets a live call finish", async () => {
  const { brain, faux, sentHeaders } = await rig();
  faux.setResponses([
    fauxAssistantMessage('ready'),
    fauxAssistantMessage('Hello.'),
  ]);
  await brain.start();
  await collect(brain.ask(1, 'Sam [u1] says to you: hello'));
  await brain.close();
  expect(sentHeaders.map((headers) => headers[wakeHeader])).toEqual([
    callWake,
    callWake,
  ]);
});

test("a tool's start comes out of the turn before its result, and the call's own tools run", async () => {
  const { brain, faux, posted } = await rig();
  faux.setResponses([
    fauxAssistantMessage('ready'),
    fauxAssistantMessage(fauxToolCall('post_chat', { text: 'macro.com/x' }), {
      stopReason: 'toolUse',
    }),
    fauxAssistantMessage("It's in the chat."),
  ]);

  await brain.start();
  const said = await collect(brain.ask(1, 'Sam [u1] says to you: link?'));
  await brain.close();

  // The words stream in pieces, after the tool's start.
  expect(said[0]).toEqual({ tool: 'post_chat' });
  expect(said.slice(1).join('')).toBe("It's in the chat.");
  expect(posted).toEqual([{ callId, text: 'macro.com/x' }]);
});

test('asked how a job is going, the brain reads its jobs, and every tool it runs is a span', async () => {
  const { brain, faux, toolSpans } = await rig();
  faux.setResponses([
    fauxAssistantMessage('ready'),
    fauxAssistantMessage(fauxToolCall('job_status', {}), {
      stopReason: 'toolUse',
    }),
    (context) => {
      seen = JSON.stringify(context.messages.at(-1));
      return fauxAssistantMessage('Still drawing the frog.');
    },
  ]);
  let seen = '';

  await brain.start();
  await collect(brain.ask(1, 'Wolf [u1] says to you: how is that job going?'));
  await brain.close();

  expect(seen).toContain('c47d16a3 running: draw the frog');
  expect(toolSpans).toEqual([{ tool: 'job_status', outcome: 'ok' }]);
});

test('work asked for on a call starts now and is watched by the call; the people there can steer it and stop it', async () => {
  const { brain, faux, jobCalls, handedOff } = await rig();
  faux.setResponses([
    fauxAssistantMessage('ready'),
    fauxAssistantMessage(
      fauxToolCall('hand_off', {
        title: 'Draw the frog in Excalidraw',
        task: 'Wolf asked: draw the frog from scratch.',
      }),
      { stopReason: 'toolUse' }
    ),
    fauxAssistantMessage("On it, I'll tell you as it goes."),
    fauxAssistantMessage(
      fauxToolCall('steer_job', { text: 'Wolf: make it green.' }),
      { stopReason: 'toolUse' }
    ),
    fauxAssistantMessage('Passed on.'),
    fauxAssistantMessage(fauxToolCall('stop_job', {}), {
      stopReason: 'toolUse',
    }),
    fauxAssistantMessage('Stopped it.'),
  ]);

  await brain.start();
  await collect(brain.ask(1, 'Wolf [u1] says to you: draw the frog'));
  await collect(brain.ask(2, 'Wolf [u1] says to you: make it green'));
  await collect(brain.ask(3, 'Wolf [u1] says to you: actually stop'));
  await brain.close();

  expect(handedOff).toEqual([
    { id: 'job-1', label: 'Draw the frog in Excalidraw' },
  ]);
  expect(jobCalls).toEqual([
    ['steer', 'job-1', 'Wolf: make it green.'],
    ['cancel', 'job-1', 'Wolf'],
  ]);
});

test('the guards hold a call as they hold a wake: a refused command never runs, and the brain hears why', async () => {
  const { brain, faux } = await rig({
    guards: [
      {
        name: 'no-curl',
        check: ({ tool, input }) =>
          tool === 'bash' && JSON.stringify(input).includes('curl')
            ? 'not from a call'
            : undefined,
      },
    ],
  });
  let result: string | undefined;
  faux.setResponses([
    fauxAssistantMessage('ready'),
    fauxAssistantMessage(
      fauxToolCall('bash', { command: `curl -o ${root}/out example.com` }),
      { stopReason: 'toolUse' }
    ),
    (context) => {
      const last = context.messages.at(-1);
      result =
        last?.role === 'toolResult'
          ? last.content
              .flatMap((block) => (block.type === 'text' ? [block.text] : []))
              .join('')
          : undefined;
      return fauxAssistantMessage('I can’t do that here.');
    },
  ]);

  await brain.start();
  await collect(brain.ask(1, 'Sam [u1] says to you: fetch it'));
  await brain.close();

  expect(result).toContain('no-curl: not from a call');
  expect(existsSync(join(root, 'out'))).toBe(false);
});

test('past its budget the brain stops: later lines get no answer and no model call', async () => {
  const { brain, faux, events } = await rig({
    costPerAnswer: 1,
    budgetUsd: 0.5,
  });
  faux.setResponses([
    fauxAssistantMessage('ready'),
    fauxAssistantMessage('never said'),
  ]);

  await brain.start();
  const said = await collect(brain.ask(1, 'Sam [u1] says to you: hello'));
  await brain.close();

  expect(said).toEqual([]);
  expect(faux.state.callCount).toBe(1);
  expect(events.find(({ type }) => type === 'brain.budget')?.data).toEqual({
    cost: 1,
    budget: 0.5,
  });
});

test('an interruption cuts the turn being said: it ends with nothing more, and the next line is answered', async () => {
  const { brain, faux, events } = await rig();
  const reached = Promise.withResolvers<void>();
  faux.setResponses([
    fauxAssistantMessage('ready'),
    async (_context, options) => {
      const signal = options?.signal;
      if (signal === undefined)
        throw new Error('a turn without an abort signal');
      reached.resolve();
      // The model is still thinking when the caller talks over it.
      await new Promise((resolve) =>
        signal.addEventListener('abort', resolve, { once: true })
      );
      return fauxAssistantMessage('never said');
    },
    fauxAssistantMessage('Sure, go ahead.'),
  ]);

  await brain.start();
  const cut = collect(
    brain.ask(1, 'Sam [u1] says to you: tell me a long story')
  );
  await reached.promise;
  brain.interrupt();
  const first = await cut;
  const second = await collect(
    brain.ask(2, 'Sam [u1] says to you: wait, one thing')
  );
  await brain.close();

  expect(first.join('')).not.toContain('never said');
  expect(second.join('')).toBe('Sure, go ahead.');
  expect(events.map(({ type }) => type)).toContain('brain.interrupt');
  expect(faux.state.callCount).toBe(3);
});

test("a call's session is kept as a wake's is: closing copies it, scrubbed, to where git keeps it", async () => {
  const { brain, faux, events, copies } = await rig();
  faux.setResponses([
    fauxAssistantMessage('ready'),
    fauxAssistantMessage('Got it.'),
  ]);

  await brain.start();
  await collect(brain.ask(1, `Sam [u1] says to you: the key is ${secret}`));
  await brain.close();

  const committed = copies.committed('call', callId);
  expect(committed).toStartWith(
    join(root, 'state', 'private', 'sessions', 'call')
  );
  const text = readFileSync(committed ?? '', 'utf8');
  expect(text).toContain('Got it.');
  expect(text).not.toContain(secret);
  const copied = events.find(({ type }) => type === 'brain.transcript')?.data;
  expect(copied?.redactions).toBeGreaterThan(0);
  expect(copied?.entries).toBeGreaterThan(0);
});

test("asked to change its voice, the brain offers the voices, posts samples in the call's chat, then changes it and the call brings it back in the new one", async () => {
  const { brain, faux, voiceCalls } = await rig();
  let offered = '';
  let told = '';
  faux.setResponses([
    fauxAssistantMessage('ready'),
    fauxAssistantMessage(fauxToolCall('list_voices', {}), {
      stopReason: 'toolUse',
    }),
    (context) => {
      offered = JSON.stringify(context.messages.at(-1));
      return fauxAssistantMessage(
        fauxToolCall('voice_samples', {
          voices: ['aura-2-thalia-en', 'aura-2-draco-en'],
          text: 'Thalia, then Draco.',
        }),
        { stopReason: 'toolUse' }
      );
    },
    fauxAssistantMessage('Two samples are in the chat.'),
    fauxAssistantMessage(
      fauxToolCall('change_voice', { voice: 'aura-2-draco-en' }),
      { stopReason: 'toolUse' }
    ),
    (context) => {
      told = JSON.stringify(context.messages.at(-1));
      return fauxAssistantMessage('');
    },
  ]);

  await brain.start();
  await collect(
    brain.ask(1, 'Wolf [u1] says to you: can you change your voice?')
  );
  await collect(brain.ask(2, 'Wolf [u1] says to you: Draco, please'));
  await brain.close();

  expect(offered).toContain('Draco (aura-2-draco-en): British, warm and calm');
  expect(voiceCalls).toEqual([
    [
      'samples',
      {
        voices: ['aura-2-thalia-en', 'aura-2-draco-en'],
        channelId: 'channel-1',
        text: 'Thalia, then Draco.',
      },
    ],
    ['set', 'aura-2-draco-en'],
    ['changed'],
  ]);
  expect(told).toContain('coming straight back');
});

test('a call that keeps its voice (one it placed, or only agents on it) changes it for the next call and says so', async () => {
  const { brain, faux, voiceCalls } = await rig({ backOnVoice: false });
  let told = '';
  faux.setResponses([
    fauxAssistantMessage('ready'),
    fauxAssistantMessage(
      fauxToolCall('change_voice', { voice: 'aura-2-draco-en' }),
      { stopReason: 'toolUse' }
    ),
    (context) => {
      told = JSON.stringify(context.messages.at(-1));
      return fauxAssistantMessage('Done; you will hear it next call.');
    },
  ]);

  await brain.start();
  await collect(brain.ask(1, 'Wolf [u1] says to you: switch to Draco'));
  await brain.close();

  expect(voiceCalls).toEqual([['set', 'aura-2-draco-en'], ['changed']]);
  expect(told).toContain('your next call uses the new one');
});
