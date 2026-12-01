import { describe, expect, test } from 'bun:test';
import type { CreatePrivateLinkData } from '../generated/storage/types.gen';
import { AgentSession } from '../src/entities/agent-sessions/agent-session';
import { Channel } from '../src/entities/channels/channel';
import { Message } from '../src/entities/channels/message';
import { Document } from '../src/entities/documents/document';
import { PrivateLinksNamespace } from '../src/entities/private-links/namespace';
import { Task } from '../src/entities/tasks/task';
import type { MacroClient } from '../src/utils/client';

function privateLinks() {
  const created: Pick<CreatePrivateLinkData, 'body'>[] = [];
  const client = {
    webAppUrl: 'https://macro.example',
    storage: {
      createPrivateLink: async (
        options: Pick<CreatePrivateLinkData, 'body'>,
      ) => {
        created.push(options);
        return { data: { token: 'AbCdEfGhIjKlMnOpQrStUv' } };
      },
    },
  } as unknown as MacroClient;
  return { client, created, links: new PrivateLinksNamespace(client) };
}

describe('private links', () => {
  test("a document's link points at its page under its own access", async () => {
    const { client, created, links } = privateLinks();

    const link = await links.create(Document.byId(client, 'doc-1'));

    expect(link).toBe('https://macro.example/app/l/AbCdEfGhIjKlMnOpQrStUv');
    expect(created).toEqual([
      {
        body: { entityType: 'document', entityId: 'doc-1', path: '/md/doc-1' },
      },
    ]);
  });

  test("a task's link opens its task page", async () => {
    const { client, created, links } = privateLinks();

    await links.create(Task.byId(client, 'task-1'));

    expect(created[0]?.body).toEqual({
      entityType: 'document',
      entityId: 'task-1',
      path: '/task/task-1',
    });
  });

  test("a message's link opens it in its channel, for the channel's members", async () => {
    const { client, created, links } = privateLinks();

    await links.create(Message.byId(client, 'channel-1', 'message-1'));

    expect(created[0]?.body).toEqual({
      entityType: 'channel',
      entityId: 'channel-1',
      path: '/channel/channel-1?channel_message_id=message-1',
    });
  });

  test('channels and agent sessions link to their own pages', async () => {
    const { client, created, links } = privateLinks();

    await links.create(Channel.byId(client, 'channel-1'));
    await links.create(AgentSession.byId(client, 'session-1'));

    expect(created.map(({ body }) => body)).toEqual([
      { entityType: 'channel', entityId: 'channel-1', path: '/channel/channel-1' },
      {
        entityType: 'agent_session',
        entityId: 'session-1',
        path: '/agent/session-1',
      },
    ]);
  });
});
