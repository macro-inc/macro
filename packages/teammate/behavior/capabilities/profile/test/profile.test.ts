import { expect, test } from 'bun:test';
import { portraitSvg } from '@macro-inc/agent-portrait';
import { Macro } from '@macro-inc/sdk';
import { passthrough } from '../../../agent/trace.ts';
import type { OwnProfileChange, ProfilePorts } from '../context.ts';
import {
  listVoices,
  sendVoiceSamples,
  setVoice,
  updateMyProfile,
} from '../index.ts';

const macro = new Macro({ auth: { type: 'user', apiKey: 'mak_test' } });
const stored = macro.images.byId('face-1');

/** Ports that record what was drawn, stored and changed, and answer as Macro does. */
const recording = () => {
  const drawn: string[] = [];
  const squared: string[] = [];
  const changes: OwnProfileChange[] = [];
  const samples: {
    models: readonly string[];
    channelId: string;
    text: string;
  }[] = [];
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
    sendSamples: async (input) => {
      samples.push(input);
      return 'message-1';
    },
  };
  return { profile, drawn, squared, changes, samples };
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
  const context = { profile, trace: passthrough };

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
  const { profile, samples, changes } = recording();

  const sent = await sendVoiceSamples(
    { profile, trace: passthrough },
    {
      voices: ['aura-2-thalia-en', ' aura-2-orion-en'],
      channelId: 'dm-1',
      text: 'First Thalia, then Orion: which do you like?',
    }
  );

  expect(sent).toEqual({ messageId: 'message-1', voices: 2 });
  expect(samples).toEqual([
    {
      models: ['aura-2-thalia-en', 'aura-2-orion-en'],
      channelId: 'dm-1',
      text: 'First Thalia, then Orion: which do you like?',
    },
  ]);
  // Hearing them changes nothing.
  expect(changes).toEqual([]);
});

test('samples are only of listed voices, at most four at once', async () => {
  const { profile, samples } = recording();
  const send = (voices: string[]) =>
    sendVoiceSamples(
      { profile, trace: passthrough },
      { voices, channelId: 'dm-1', text: 'Have a listen.' }
    );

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
  expect(samples).toEqual([]);
});
