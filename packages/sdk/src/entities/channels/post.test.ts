import { describe, expect, test } from 'bun:test';
import type { EntityMessageCreateData } from '../../../generated/storage/types.gen';
import { MacroError } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { StaticAudio } from '../audio/audio';
import { Document } from '../documents/document';
import { StaticFile } from '../files/file';
import { StaticImage } from '../images/image';
import { Channel } from './channel';
import { Message } from './message';
import { Thread } from './thread';

function recordingClient(): {
  client: MacroClient;
  bodies: EntityMessageCreateData['body'][];
} {
  const bodies: EntityMessageCreateData['body'][] = [];
  const client = {
    authConfig: { type: 'user' },
    hosts: { 'static-files': 'https://static.example' },
    storage: {
      entityMessageCreate: async ({
        body,
      }: {
        body: EntityMessageCreateData['body'];
      }) => {
        bodies.push(body);
        return { data: { id: 'message' } };
      },
    },
  } as unknown as MacroClient;
  return { client, bodies };
}

describe('channel.send with documents', () => {
  test('attaches each document after the images', async () => {
    const { client, bodies } = recordingClient();

    await Channel.byId(client, 'channel').send('the plan and the chart', {
      images: [StaticImage.byId(client, 'chart', { width: 640, height: 480 })],
      documents: [Document.byId(client, 'plan')],
    });

    expect(bodies.map((body) => body.attachments)).toEqual([
      [
        {
          entity_type: 'static/image',
          entity_id: 'chart',
          width: 640,
          height: 480,
        },
        {
          entity_type: 'document',
          entity_id: 'plan',
        },
      ],
    ]);
  });

  test('replies in a thread with a document attached', async () => {
    const { client, bodies } = recordingClient();

    await new Thread(client, 'channel', 'root').reply('here it is', {
      documents: [Document.byId(client, 'plan')],
    });

    expect(bodies).toHaveLength(1);
    expect(bodies[0]?.thread_id).toBe('root');
    expect(bodies[0]?.attachments).toEqual([
      {
        entity_type: 'document',
        entity_id: 'plan',
      },
    ]);
  });

  test('a user-owned bot on the webhook endpoint refuses documents', async () => {
    const client = {
      authConfig: { type: 'bot' },
      hasActingUser: () => false,
      selfBot: async () => ({ owner: { type: 'user' } }),
      storage: {
        postChannelBotWebhook: async () => {
          throw new Error('must not post');
        },
      },
    } as unknown as MacroClient;

    await expect(
      Channel.byId(client, 'channel').send('the plan', {
        documents: [Document.byId(client, 'plan')],
      }),
    ).rejects.toBeInstanceOf(MacroError);
  });
});

describe('silent posts', () => {
  test('a send notifies by default and a silent one asks for no notification', async () => {
    const { client, bodies } = recordingClient();
    const channel = Channel.byId(client, 'channel');

    await channel.send('build started');
    await channel.send('build finished', { silent: true });
    await new Thread(client, 'channel', 'root').reply('log attached', {
      silent: true,
    });
    await Message.byId(client, 'channel', 'root').reply('retrying', {
      silent: true,
    });

    expect(bodies.map((body) => body.notification_policy)).toEqual([
      'Default',
      'Silent',
      'Silent',
      'Silent',
    ]);
  });

  test('a user-owned bot on the webhook endpoint posts silently too', async () => {
    const webhookBodies: unknown[] = [];
    const client = {
      authConfig: { type: 'bot' },
      hasActingUser: () => false,
      selfBot: async () => ({ owner: { type: 'user' } }),
      storage: {
        postChannelBotWebhook: async ({ body }: { body: unknown }) => {
          webhookBodies.push(body);
          return { data: { message_id: 'message' } };
        },
      },
    } as unknown as MacroClient;

    await Channel.byId(client, 'channel').send('build finished', {
      silent: true,
    });

    expect(webhookBodies).toEqual([
      { content: 'build finished', notification_policy: 'Silent' },
    ]);
  });
});

describe('channel.send with audio', () => {
  test('attaches audio to play inline, as a voice memo is', async () => {
    const { client, bodies } = recordingClient();

    await Channel.byId(client, 'channel').send('How Thalia sounds', {
      audio: [StaticAudio.byId(client, 'thalia')],
    });

    expect(bodies.map((body) => body.attachments)).toEqual([
      [{ entity_type: 'static/audio', entity_id: 'thalia' }],
    ]);
  });
});

describe('channel.send with videos', () => {
  test('attaches each video as a static video, with its size when known', async () => {
    const { client, bodies } = recordingClient();
    const upload = StaticFile.byId(client, 'clip');

    await Channel.byId(client, 'channel').send('the walkthrough', {
      videos: [upload.asVideo({ width: 1080, height: 1920 }), upload.asVideo()],
    });

    expect(bodies.map((body) => body.attachments)).toEqual([
      [
        {
          entity_type: 'static/video',
          entity_id: 'clip',
          width: 1080,
          height: 1920,
        },
        {
          entity_type: 'static/video',
          entity_id: 'clip',
          width: null,
          height: null,
        },
      ],
    ]);
  });
});
