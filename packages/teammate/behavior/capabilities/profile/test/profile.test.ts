import { expect, test } from 'bun:test';
import { portraitSvg } from '@macro-inc/agent-portrait';
import { Macro } from '@macro-inc/sdk';
import { fakeChat } from '../../../../testing/chat.ts';
import { filePausedReplies } from '../../../agent/paused.ts';
import { passthrough } from '../../../agent/trace.ts';
import { wakes } from '../../../agent/wakes.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import { replyTurn } from '../../../events/handlers/chat.ts';
import type { Conversation, Queued } from '../../chat/entry.ts';
import type { Audio } from '../../chat/macro.ts';
import {
  AlreadyAnswered,
  type Receipt,
  receipts,
} from '../../chat/receipts.ts';
import type { OwnProfileChange, ProfilePorts } from '../context.ts';
import {
  listVoices,
  sendVoiceSamples,
  setVoice,
  updateMyProfile,
} from '../index.ts';

const macro = new Macro({ auth: { type: 'user', apiKey: 'mak_test' } });
const stored = macro.images.byId('face-1');

const sampleClip = (model: string): Audio => ({
  bytes: new Uint8Array([model.length]),
  fileName: `${model}.wav`,
  contentType: 'audio/wav',
});

/** Ports that record what was drawn, stored and changed, and answer as Macro does. */
const recording = () => {
  const drawn: string[] = [];
  const squared: string[] = [];
  const changes: OwnProfileChange[] = [];
  const sampled: (readonly string[])[] = [];
  const filed: Omit<Receipt, 'at'>[] = [];
  const stopped: string[] = [];
  const chat = fakeChat();
  const profile: ProfilePorts = {
    draw: async (svg) => {
      drawn.push(svg);
      return new Uint8Array([1, 2, 3]);
    },
    square: async (source) => {
      squared.push(source);
      return new Uint8Array([4, 5, 6]);
    },
    store: async () => stored,
    update: async (change) => {
      changes.push(change);
      return {
        name: change.name ?? 'Sam Rivera',
        role: change.role ?? 'Runs vendor relations.',
        ...(change.picture?.look === undefined
          ? {}
          : { portrait: change.picture.look }),
      };
    },
    voices: async () => [
      {
        model: 'aura-2-thalia-en',
        name: 'Thalia',
        description: 'American, feminine',
      },
      {
        model: 'aura-2-orion-en',
        name: 'Orion',
        description: 'American, masculine',
      },
    ],
    voiceSamples: async (models) => {
      sampled.push(models);
      return models.map(sampleClip);
    },
  };
  const sampleContext = {
    profile,
    chat,
    receipts: {
      claim: async () => true,
      unclaim: async () => undefined,
      record: async (receipt: Omit<Receipt, 'at'>) => {
        filed.push(receipt);
      },
    },
    typing: {
      stop: async (channelId: string) => {
        stopped.push(channelId);
      },
    },
    trace: passthrough,
  };
  return {
    profile,
    chat,
    sampleContext,
    drawn,
    squared,
    changes,
    sampled,
    filed,
    stopped,
  };
};

test('an agent asked for a new face draws the shared portrait, stores it and changes its own record', async () => {
  const { profile, drawn, changes } = recording();

  const updated = await updateMyProfile(
    { profile, trace: passthrough },
    { portrait: { colour: 'teal', background: 'dunes' }, name: 'Ada' }
  );

  expect(drawn).toEqual([portraitSvg({ colour: 'teal', background: 'dunes' })]);
  expect(drawn[0]).toStartWith(
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40" width="256" height="256">'
  );
  expect(changes).toEqual([
    {
      name: 'Ada',
      role: undefined,
      picture: { image: stored, look: { colour: 'teal', background: 'dunes' } },
    },
  ]);
  expect(updated).toEqual({
    name: 'Ada',
    role: 'Runs vendor relations.',
    portrait: { colour: 'teal', background: 'dunes' },
  });
});

test('an image of its own is squared and stored without a look', async () => {
  const { profile, drawn, squared, changes } = recording();

  await updateMyProfile(
    { profile, trace: passthrough },
    { image: 'state/private/face.jpg' }
  );

  expect(drawn).toEqual([]);
  expect(squared).toEqual(['state/private/face.jpg']);
  expect(changes).toEqual([
    {
      name: undefined,
      role: undefined,
      picture: { image: stored, look: undefined },
    },
  ]);
});

test('a role alone changes only the role', async () => {
  const { profile, changes } = recording();

  await updateMyProfile(
    { profile, trace: passthrough },
    { role: 'Runs payroll.' }
  );

  expect(changes).toEqual([
    { name: undefined, role: 'Runs payroll.', picture: undefined },
  ]);
});

test('a colour outside the palette, both a portrait and an image, or nothing at all change nothing', async () => {
  const { profile, changes } = recording();
  const context = { profile, trace: passthrough };

  await expect(
    updateMyProfile(context, {
      portrait: JSON.parse('{"colour": "green", "background": "dunes"}'),
    })
  ).rejects.toThrow();
  await expect(
    updateMyProfile(context, {
      portrait: { colour: 'teal', background: 'dunes' },
      image: 'face.png',
    })
  ).rejects.toThrow('give a portrait or an image, not both');
  await expect(updateMyProfile(context, {})).rejects.toThrow(
    'nothing to change'
  );
  expect(changes).toEqual([]);
});

test('voices come with a short description, and setVoice saves a listed one for the next call', async () => {
  const { profile, changes } = recording();
  let refreshed = 0;
  const context = {
    profile: {
      ...profile,
      refreshVoice: async () => {
        refreshed += 1;
      },
    },
    trace: passthrough,
  };

  expect(await listVoices(context)).toEqual([
    {
      model: 'aura-2-thalia-en',
      name: 'Thalia',
      description: 'American, feminine',
    },
    {
      model: 'aura-2-orion-en',
      name: 'Orion',
      description: 'American, masculine',
    },
  ]);
  expect(await setVoice(context, { voice: 'aura-2-orion-en' })).toEqual({
    voice: 'Orion',
    model: 'aura-2-orion-en',
  });
  expect(changes).toEqual([{ voice: 'aura-2-orion-en' }]);
  expect(refreshed).toBe(1);
});

test('setVoice still succeeds when refreshing local refs fails (best-effort when offline)', async () => {
  const { profile, changes } = recording();
  const context = {
    profile: {
      ...profile,
      refreshVoice: async () => {
        throw new Error('offline');
      },
    },
    trace: passthrough,
  };

  expect(await setVoice(context, { voice: 'aura-2-orion-en' })).toEqual({
    voice: 'Orion',
    model: 'aura-2-orion-en',
  });
  expect(changes).toEqual([{ voice: 'aura-2-orion-en' }]);
});

test('a voice that is not listed, or not a voice, is refused before anything changes', async () => {
  const { profile, changes } = recording();
  const context = { profile, trace: passthrough };

  await expect(setVoice(context, { voice: 'aura-2-zeus-en' })).rejects.toThrow(
    "isn't one of your voices"
  );
  await expect(setVoice(context, { voice: 'thalia' })).rejects.toThrow();
  expect(changes).toEqual([]);
});

test('an agent lets someone hear a few voices in one message before changing its own', async () => {
  const { sampleContext, chat, sampled, filed, stopped, changes } = recording();

  const sent = await sendVoiceSamples(sampleContext, {
    voices: ['aura-2-thalia-en', ' aura-2-orion-en'],
    channelId: 'dm-1',
    text: 'First Thalia, then Orion: which do you like?',
  });

  expect(sent).toEqual({ messageId: 'message-1', voices: 2 });
  expect(sampled).toEqual([['aura-2-thalia-en', 'aura-2-orion-en']]);
  expect(chat.said).toEqual([
    {
      kind: 'send',
      channelId: 'dm-1',
      text: 'First Thalia, then Orion: which do you like?',
      audio: [sampleClip('aura-2-thalia-en'), sampleClip('aura-2-orion-en')],
    },
  ]);
  expect(filed).toEqual([
    { kind: 'post', channelId: 'dm-1', messageId: 'message-1' },
  ]);
  expect(stopped).toEqual(['dm-1']);
  // Hearing them changes nothing.
  expect(changes).toEqual([]);
});

test('samples are only of listed voices, at most four at once', async () => {
  const { sampleContext, chat, sampled, filed } = recording();
  const send = (voices: string[]) =>
    sendVoiceSamples(sampleContext, {
      voices,
      channelId: 'dm-1',
      text: 'Have a listen.',
    });

  await expect(send(['aura-2-zeus-en'])).rejects.toThrow('listVoices');
  await expect(send([])).rejects.toThrow();
  await expect(
    send([
      'aura-2-thalia-en',
      'aura-2-orion-en',
      'aura-2-thalia-en',
      'aura-2-orion-en',
      'aura-2-thalia-en',
    ])
  ).rejects.toThrow();
  expect(sampled).toEqual([]);
  expect(chat.said).toEqual([]);
  expect(filed).toEqual([]);
});

test('sending voice samples in a reply turn records a delivery receipt so chat.turn does not enqueue a rescue', async () => {
  const disk = memoryDisk();
  const clock = fixedClock('2026-12-08T12:00:00Z');
  const store = (wakeId: string | undefined) =>
    receipts({
      disk,
      join,
      directory: 'run/chat/receipts',
      clock,
      wakeId,
      id: () => crypto.randomUUID(),
    });
  const registry = wakes();
  const { profile, chat } = recording();
  const dmMessage: Queued = {
    id: 'm1',
    root: 'm1',
    thread: null,
    dm: true,
    from: 'Ada',
    sender_id: 'macro|ada@example.com',
    at: '2026-12-08T11:59:55Z',
    text: 'Can I hear a couple of voices?',
    channel_id: 'dm-1',
    channel: 'Ada',
    mentioned: false,
    p: {},
  };
  const conversation: Conversation = {
    channelId: 'dm-1',
    channel: 'Ada',
    messages: [dmMessage],
  };
  const rescued: Conversation[] = [];
  const answered: string[] = [];
  const attributes: Record<string, unknown> = {};

  await replyTurn(conversation, 'answer', {
    typing: { stop: async () => undefined },
    history: {
      answered: async (_channel, ids) => void answered.push(...ids),
    },
    unanswered: { push: async (pushed) => void rescued.push(pushed) },
    receipts: store(undefined),
    wakes: registry,
    log: { event: async () => undefined },
    clock,
    trace: (name, run) =>
      passthrough(name, (span) =>
        run({
          ...span,
          set: (key, value) => {
            attributes[key] = value;
          },
        })
      ),
    wake: async () => {
      registry.started({ name: 'conversations', payload: conversation }, 'w1');
      await store(undefined).replying('w1', 'dm-1');
      clock.advance(2_000);
      await sendVoiceSamples(
        {
          profile,
          chat,
          receipts: store('w1'),
          typing: { stop: async () => undefined },
          trace: passthrough,
        },
        {
          voices: ['aura-2-thalia-en', 'aura-2-orion-en'],
          channelId: 'dm-1',
          text: 'Here are Thalia and Orion.',
        }
      );
      return { kind: 'done', reply: 'sent samples' };
    },
    paused: {
      ...filePausedReplies({ disk, join, directory: 'run/budget' }),
      chat,
      log: { event: async () => undefined },
      clock,
      timeZone: 'UTC',
      owner: 'macro|owner@example.com',
    },
  });

  expect(chat.said).toHaveLength(1);
  expect(rescued).toEqual([]);
  expect(answered).toEqual(['m1']);
  expect(attributes['chat.turn.answered']).toBe(true);
  expect(attributes['chat.turn.delivery']).toBe('posted');
  expect(attributes['chat.turn.result']).toBe('posted');
  expect(attributes['chat.turn.rescued']).toBe(false);
});

test('in a reply run, voice samples claim the channel once and release the claim if sending fails', async () => {
  const disk = memoryDisk();
  const clock = fixedClock('2026-12-08T12:00:00Z');
  const store = (wakeId: string | undefined) =>
    receipts({
      disk,
      join,
      directory: 'run/chat/receipts',
      clock,
      wakeId,
      id: () => crypto.randomUUID(),
    });
  await store(undefined).replying('w1', 'dm-1');
  let failOnce = true;
  const baseChat = fakeChat();
  const { profile } = recording();
  const context = {
    profile,
    chat: {
      send: async (
        channelId: string,
        text: Parameters<typeof baseChat.send>[1],
        pictures?: Parameters<typeof baseChat.send>[2],
        audio?: Parameters<typeof baseChat.send>[3]
      ) => {
        if (failOnce) {
          failOnce = false;
          throw new Error('502');
        }
        return baseChat.send(channelId, text, pictures, audio);
      },
    },
    receipts: store('w1'),
    typing: { stop: async () => undefined },
    trace: passthrough,
  };

  await expect(
    sendVoiceSamples(context, {
      voices: ['aura-2-thalia-en'],
      channelId: 'dm-1',
      text: 'Thalia.',
    })
  ).rejects.toThrow('502');
  expect(await store(undefined).of('w1')).toEqual([]);

  const sent = await sendVoiceSamples(context, {
    voices: ['aura-2-thalia-en'],
    channelId: 'dm-1',
    text: 'Thalia.',
  });
  expect(sent).toEqual({ messageId: 'message-1', voices: 1 });
  expect(await store(undefined).of('w1')).toEqual([
    {
      kind: 'post',
      channelId: 'dm-1',
      messageId: 'message-1',
      at: '2026-12-08T12:00:00Z',
    },
  ]);

  await expect(
    sendVoiceSamples(context, {
      voices: ['aura-2-orion-en'],
      channelId: 'dm-1',
      text: 'Orion.',
    })
  ).rejects.toBeInstanceOf(AlreadyAnswered);
  expect(baseChat.said).toHaveLength(1);
});
