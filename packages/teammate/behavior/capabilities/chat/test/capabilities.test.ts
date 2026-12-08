import { expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { invoke } from '../../../../test/invoke.ts';
import { fixedClock } from '../../../context/test/fakes.ts';
import { readPicture } from '../context.ts';
import { chatModule } from '../index.ts';
import type { Picture } from '../macro.ts';

/** Just enough of a chat context to see what reaches Macro. */
const rig = () => {
  const sent: unknown[] = [];
  const recalled: number[] = [];
  const spans: Record<string, unknown>[] = [];
  const context = {
    // Everyone here is on the team: contact_outsider never applies.
    contact: {
      team: async () => ({
        ids: new Set(['macro|owner@example.com', 'macro|ada@example.com']),
      }),
      mine: async () => new Set<string>(),
      mailedMe: async () => new Set<string>(),
      others: async () => [],
      posted: async () => new Set<string>(),
      useApproval: async () => false,
    },
    chat: {
      send: async (
        channelId: string,
        text: string,
        pictures: readonly Picture[]
      ) => {
        sent.push({
          op: 'send',
          channelId,
          text,
          ...(pictures.length === 0 ? {} : { pictures }),
        });
        return { id: 'm1' };
      },
      reply: async (
        channelId: string,
        root: string,
        text: string,
        pictures: readonly Picture[]
      ) => {
        sent.push({
          op: 'reply',
          channelId,
          root,
          text,
          ...(pictures.length === 0 ? {} : { pictures }),
        });
        return { id: 'm1' };
      },
      dmChannel: async (userId: string) => `dm:${userId}`,
      dm: async (userId: string, text: string) => {
        sent.push({ op: 'dm', userId, text });
        return { id: 'm1' };
      },
    },
    history: {
      recent: async (_channelId: string, count: number) => {
        recalled.push(count);
        return [];
      },
    },
    config: { owner: 'macro|owner@example.com' },
    typing: { stop: async () => undefined },
    // Outside a reply run: every send may go.
    receipts: {
      claim: async () => true,
      unclaim: async () => undefined,
      record: async () => undefined,
    },
    answered: new Map(),
    clock: fixedClock('2026-11-10T01:00:00Z'),
    // A screenshot's bytes, by its path: two bytes per file.
    readPicture: async (path: string) =>
      new Uint8Array(path === '/shots/a.png' ? [1, 1] : [2, 2]),
    trace: async (
      name: string,
      run: (span: {
        set: (key: string, value: unknown) => void;
        traceparent: () => undefined;
      }) => Promise<unknown>
    ) => {
      const span: Record<string, unknown> = { name };
      spans.push(span);
      return run({
        set: (key, value) => {
          span[key] = value;
        },
        traceparent: () => undefined,
      });
    },
  };
  return { context, sent, recalled, spans };
};

test('a message is sent trimmed', async () => {
  const { context, sent } = rig();
  await invoke(chatModule, 'postMessage', context, {
    channelId: 'c',
    text: '  hi there\n',
  });
  expect(sent).toEqual([{ op: 'send', channelId: 'c', text: 'hi there' }]);
});

test('a reply and a DM show the screenshots they are given, read from disk, and the span says how many, how big and where', async () => {
  const { context, sent, spans } = rig();
  const shot = { path: '/shots/a.png', width: 640, height: 480 };
  await invoke(chatModule, 'replyInThread', context, {
    channelId: 'c',
    root: 'r',
    text: 'Here is what I see.',
    screenshots: [shot],
  });
  await invoke(chatModule, 'dmOwner', context, {
    text: 'Both pages.',
    screenshots: [shot, { path: '/shots/b.png', width: 10, height: 20 }],
  });
  expect(sent).toEqual([
    {
      op: 'reply',
      channelId: 'c',
      root: 'r',
      text: 'Here is what I see.',
      pictures: [{ bytes: new Uint8Array([1, 1]), width: 640, height: 480 }],
    },
    {
      op: 'send',
      channelId: 'dm:macro|owner@example.com',
      text: 'Both pages.',
      pictures: [
        { bytes: new Uint8Array([1, 1]), width: 640, height: 480 },
        { bytes: new Uint8Array([2, 2]), width: 10, height: 20 },
      ],
    },
  ]);
  expect(spans).toEqual([
    {
      name: 'chat.screenshots.send',
      'chat.screenshots.to': 'reply',
      'chat.screenshots.count': 1,
      'chat.screenshots.bytes': 2,
    },
    {
      name: 'chat.screenshots.send',
      'chat.screenshots.to': 'dm',
      'chat.screenshots.count': 2,
      'chat.screenshots.bytes': 4,
    },
  ]);
});

test('only a PNG goes out as a screenshot', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'screenshots-'));
  try {
    const png = join(directory, 'shot.png');
    const text = join(directory, 'notes.png');
    await Bun.write(png, new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10, 0]));
    await Bun.write(text, 'not a picture');
    expect([...(await readPicture(png))]).toEqual([
      137, 80, 78, 71, 13, 10, 26, 10, 0,
    ]);
    await expect(readPicture(text)).rejects.toThrow('is not a PNG');
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test('an empty message or a flag is never sent', async () => {
  const { context, sent } = rig();
  for (const [made, rule] of [
    [
      await invoke(chatModule, 'postMessage', context, {
        channelId: 'c',
        text: ' ',
      }),
      'empty message',
    ],
    [
      await invoke(chatModule, 'replyInThread', context, {
        channelId: 'c',
        root: 'r',
        text: '--help',
      }),
      'refusing to send a flag as a message',
    ],
    [
      await invoke(chatModule, 'dmOwner', context, { text: ' -h ' }),
      'refusing to send a flag as a message',
    ],
    [
      await invoke(chatModule, 'dmPerson', context, {
        userId: 'macro|ada@example.com',
        text: '',
      }),
      'empty message',
    ],
  ] as const)
    expect(made.kind === 'failed' && made.error).toContain(rule);
  expect(sent).toEqual([]);
});

test('a DM goes only to a Macro id', async () => {
  const { context, sent } = rig();
  const refused = await invoke(chatModule, 'dmPerson', context, {
    userId: 'ada@example.com',
    text: 'hi',
  });
  expect(refused.kind === 'failed' && refused.error).toContain(
    'must start with "macro|"'
  );
  expect(sent).toEqual([]);
});

test('recall takes 50 unless told, and a whole count from 1 to 1000', async () => {
  const { context, recalled } = rig();
  await invoke(chatModule, 'recallConversation', context, { channelId: 'c' });
  await invoke(chatModule, 'recallConversation', context, {
    channelId: 'c',
    count: 1000,
  });
  for (const count of [0, -1, 1.5, 1001]) {
    const refused = await invoke(chatModule, 'recallConversation', context, {
      channelId: 'c',
      count,
    });
    expect(refused.kind === 'failed' && refused.error).toContain(
      'count: must be a whole number from 1 to 1000'
    );
  }
  expect(recalled).toEqual([50, 1000]);
});

test('a first DM to someone outside the team who never wrote asks first, and goes with an approval', async () => {
  const { context, sent } = rig();
  const used: string[] = [];
  const asking = {
    ...context,
    contact: {
      ...context.contact,
      useApproval: async (approval: string) => {
        used.push(approval);
        return approval === 'approved-1';
      },
    },
  };

  const refused = await invoke(chatModule, 'dmPerson', asking, {
    userId: 'macro|stranger@example.net',
    text: 'Hi, I work with your team',
  });
  const approved = await invoke(chatModule, 'dmPerson', asking, {
    userId: 'macro|stranger@example.net',
    text: 'Hi, I work with your team',
    approval: 'approved-1',
  });

  expect(refused.kind === 'failed' && refused.error).toContain(
    'dangerous_action: '
  );
  expect(refused.kind === 'failed' && refused.error).toContain(
    'contact_outsider'
  );
  expect(approved.kind).not.toBe('failed');
  expect(used).toEqual(['approved-1']);
  expect(sent).toHaveLength(1);
});
