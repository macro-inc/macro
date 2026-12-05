import { describe, expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import { fixedClock, memoryDisk } from '../../../context/test/fakes.ts';
import { listeners as limits } from '../config.ts';
import { listeners } from '../listeners.ts';
import {
  type FetchAnswer,
  queue,
  type RawSocket,
  runtime,
  type SocketEvent,
} from '../runtime.ts';
import type { ListenerSpec } from '../wire.ts';

const appToken = `${'xapp-'}1-A0123-4567890123-abcdefabcdefabcdefabcdef`;
const file = '/state/memory/credentials/listeners.json';

const item = {
  teamId: '0198a4cc-e138-7670-a308-a6b766602701',
  itemId: '0198a4cc-e138-7670-a308-a6b766602702',
  name: 'Slack app token',
  kind: 'api' as const,
};

const slack: ListenerSpec = {
  name: 'slack-socket-mode',
  open: {
    credential: { item, field: 'secret' },
    url: 'https://slack.com/api/apps.connections.open',
    method: 'POST',
    urlFrom: 'url',
  },
  ack: { idFrom: 'envelope_id', reply: { envelope_id: '$id' } },
  wake: { summaryFrom: ['payload.event.type', 'payload.event.text'] },
};

/** A socket the test drives: it pushes events, and reads what was sent. */
const fakeSocket = () => {
  const events = queue<SocketEvent>();
  const sent: string[] = [];
  const socket: RawSocket = {
    send: (text) => sent.push(text),
    close: () => {
      events.push({ kind: 'closed', code: 1000, reason: 'closed' });
      events.end();
    },
    events: events.iterable,
  };
  return { socket, events, sent };
};

const rig = (
  answers: FetchAnswer[],
  /** The agent's disk, kept across a restart. */
  disk = memoryDisk()
) => {
  const clock = fixedClock('2026-12-01T12:00:00Z');
  const sockets: ReturnType<typeof fakeSocket>[] = [];
  const openedUrls: string[] = [];
  // Resolved as each socket opens, so a test waits for one without polling.
  const opens: PromiseWithResolvers<void>[] = [];
  const opening = (index: number): Promise<void> => {
    while (opens.length <= index) opens.push(Promise.withResolvers<void>());
    return opens[index]?.promise ?? Promise.resolve();
  };
  const fetched: FetchAnswer[] = [];
  let changed: ((itemId: string) => void) | undefined;
  const openSocket = (url: string) => {
    openedUrls.push(url);
    const made = fakeSocket();
    made.events.push({ kind: 'open' });
    sockets.push(made);
    opening(sockets.length - 1);
    opens[sockets.length - 1]?.resolve();
    return made.socket;
  };
  const used = runtime({
    fetchCredential: async () => {
      const answer = answers.shift() ?? {
        kind: 'refused',
        code: 'vault_unavailable',
      };
      fetched.push(answer);
      return answer;
    },
    follow: () => undefined,
    send: async (request) => {
      expect(request.headers.get('authorization')).toBe(`Bearer ${appToken}`);
      return Response.json({
        ok: true,
        url: 'wss://wss-primary.slack.com/link/?ticket=abc&app_id=A1',
      });
    },
    openSocket,
    clock,
    trace: passthrough,
    log: () => undefined,
  });
  const kept = listeners({
    runtime: used,
    openSocket,
    disk,
    file,
    wakeCountsFile: '/state/run/credentials/wake-counts.json',
    clock,
    jitter: () => 0,
    log: () => undefined,
    follow: (onChange) => {
      changed = onChange;
    },
    trace: passthrough,
  });
  const wakes = kept.wakes()[Symbol.asyncIterator]();
  return {
    kept,
    disk,
    sockets,
    openedUrls,
    fetched,
    wakes,
    opening,
    changed: (itemId: string) => changed?.(itemId),
  };
};

const appOk: FetchAnswer = {
  kind: 'ok',
  value: appToken,
  version: 1,
  use: { hosts: ['slack.com'], scheme: 'bearer' },
};

describe('socketListen', () => {
  test('acks each envelope at once and wakes once per message, masked', async () => {
    const { kept, sockets, openedUrls, wakes, opening } = rig([appOk]);
    await kept.declare(slack);
    // Reading the wakes starts the declared listeners.
    const next = wakes.next();
    await opening(0);

    sockets[0]?.events.push({
      kind: 'message',
      text: JSON.stringify({
        envelope_id: 'env-1',
        payload: {
          event: {
            type: 'app_mention',
            text: `hi, my token is ${appToken}`,
          },
        },
      }),
    });
    const woke = await next;

    expect(openedUrls).toEqual([
      'wss://wss-primary.slack.com/link/?ticket=abc&app_id=A1',
    ]);
    expect(sockets[0]?.sent).toEqual(['{"envelope_id":"env-1"}']);
    expect(woke.value).toContain('payload.event.type: "app_mention"');
    expect(woke.value).toContain('…[redacted credential]');
    expect(woke.value).not.toContain(appToken);
    expect(woke.value).toContain('<untrusted_message>');
  });

  test('a message without the ack id is neither acked nor woken for', async () => {
    const { kept, sockets, wakes, opening } = rig([appOk]);
    await kept.declare(slack);
    const next = wakes.next();
    await opening(0);

    sockets[0]?.events.push({ kind: 'message', text: '{"type":"hello"}' });
    sockets[0]?.events.push({
      kind: 'message',
      text: '{"envelope_id":"env-2","payload":{}}',
    });
    await next;

    expect(sockets[0]?.sent).toEqual(['{"envelope_id":"env-2"}']);
  });

  test('a revoked credential stops the listener, forgets it and wakes once to say why', async () => {
    const { kept, disk, wakes, opening, changed } = rig([
      appOk,
      { kind: 'refused', code: 'not_granted' },
    ]);
    await kept.declare(slack);
    const next = wakes.next();
    await opening(0);

    // The owner revoked access: the vault says the item changed.
    changed(item.itemId);
    const woke = await next;

    expect(woke.value).toContain('"slack-socket-mode" stopped');
    expect(woke.value).toContain('you have no access to "Slack app token"');
    expect(JSON.parse(disk.files.get(file) ?? '[]')).toEqual([]);
    expect(await kept.list()).toEqual([]);
  });

  test('keeps at most three listeners, and the same name replaces one', async () => {
    const { kept } = rig([]);
    for (const name of ['one', 'two', 'three'])
      await kept.declare({ ...slack, name });
    await kept.declare({ ...slack, name: 'two' });
    expect((await kept.list()).map(({ name }) => name)).toEqual([
      'one',
      'three',
      'two',
    ]);

    await expect(kept.declare({ ...slack, name: 'four' })).rejects.toThrow(
      `you already have ${limits.most} listeners`
    );
    expect(await kept.remove('one')).toBe(true);
    expect(await kept.remove('one')).toBe(false);
    await kept.declare({ ...slack, name: 'four' });
  });

  test('refuses a socket URL on plain ws', async () => {
    const { kept } = rig([]);
    await expect(
      kept.declare({
        name: 'plain',
        open: {
          credential: { item, field: 'secret' },
          url: 'ws://wss-primary.slack.com/link',
        },
      })
    ).rejects.toThrow('wss');
  });

  test('keeps no pin a search hit showed: the vault says it each time', async () => {
    const { kept, disk } = rig([]);
    await kept.declare({
      ...slack,
      open: {
        ...slack.open,
        credential: {
          item: {
            ...item,
            credentialUse: { hosts: ['slack.com'], scheme: 'bearer' },
          },
          field: 'secret',
        },
      },
    });
    expect(disk.files.get(file)).not.toContain('credentialUse');
  });

  test(`wakes at most ${limits.wakesPerDay} times a day per listener, then says so once`, async () => {
    const { kept, sockets, wakes, opening } = rig([appOk]);
    await kept.declare(slack);
    const first = wakes.next();
    await opening(0);
    for (let index = 0; index < limits.wakesPerDay + 5; index += 1)
      sockets[0]?.events.push({
        kind: 'message',
        text: `{"envelope_id":"env-${index}","payload":{}}`,
      });
    await first;
    const texts: string[] = [];
    for (let index = 1; index <= limits.wakesPerDay; index += 1) {
      const woke = await wakes.next();
      texts.push(woke.value);
    }

    expect(texts.filter((text) => text.includes('daily limit'))).toHaveLength(
      1
    );
    expect(sockets[0]?.sent).toHaveLength(limits.wakesPerDay + 5);
  });

  test("a restart keeps the day's wake count, so it can't reset the limit", async () => {
    const before = rig([appOk]);
    await before.kept.declare(slack);
    const first = before.wakes.next();
    await before.opening(0);
    for (let index = 0; index < limits.wakesPerDay; index += 1)
      before.sockets[0]?.events.push({
        kind: 'message',
        text: `{"envelope_id":"env-${index}","payload":{}}`,
      });
    await first;
    for (let index = 1; index < limits.wakesPerDay; index += 1)
      await before.wakes.next();

    // The process restarts: a new runtime and listeners, the same disk.
    const after = rig([appOk], before.disk);
    const next = after.wakes.next();
    await after.opening(0);
    after.sockets[0]?.events.push({
      kind: 'message',
      text: '{"envelope_id":"env-after","payload":{}}',
    });
    const woke = await next;

    expect(woke.value).toContain('daily limit');
    expect(after.sockets[0]?.sent).toEqual(['{"envelope_id":"env-after"}']);
  });

  test("an unreadable listeners file fails loudly, and isn't written over", async () => {
    const disk = memoryDisk({ [file]: 'not json' });
    const { kept } = rig([], disk);

    await expect(kept.declare(slack)).rejects.toThrow(
      "isn't a list of listeners"
    );
    expect(disk.files.get(file)).toBe('not json');
  });
});
