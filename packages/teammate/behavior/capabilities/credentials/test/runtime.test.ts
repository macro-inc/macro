import { describe, expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import { fixedClock } from '../../../context/test/fakes.ts';
import { pinned } from '../pin.ts';
import {
  type FetchAnswer,
  type FetchCredential,
  type OpenSocket,
  queue,
  runtime,
  type SocketEvent,
} from '../runtime.ts';

const token = `${'xoxb-'}1234567890-abcdefghijklmnopqrstuvwx`;

const item = {
  teamId: '0198a4cc-e138-7670-a308-a6b766602701',
  itemId: '0198a4cc-e138-7670-a308-a6b766602702',
  name: 'Slack bot token',
  kind: 'api' as const,
};

const pinnedToSlack: FetchAnswer = {
  kind: 'ok',
  value: token,
  version: 3,
  use: { hosts: ['slack.com'], scheme: 'bearer' },
};

/** A runtime whose vault answers `answers` in turn, and whose hosts answer `host`. */
const rig = (
  answers: FetchAnswer[],
  host: (request: Request) => Promise<Response> = async () =>
    Response.json({ ok: true })
) => {
  const fetched: Parameters<FetchCredential>[0][] = [];
  const sent: Request[] = [];
  const clock = fixedClock('2026-12-01T12:00:00Z');
  const openSocket: OpenSocket = () => {
    throw new Error('no socket here');
  };
  const used = runtime({
    fetchCredential: async (input) => {
      fetched.push(input);
      const answer = answers.shift();
      if (answer === undefined)
        throw new Error('the vault was asked too often');
      return answer;
    },
    follow: () => undefined,
    send: async (request) => {
      sent.push(request);
      return host(request);
    },
    openSocket,
    clock,
    trace: passthrough,
    log: () => undefined,
  });
  return { used, fetched, sent, clock };
};

describe('pinned', () => {
  test('takes the exact host, and one label under a wildcard', () => {
    expect(pinned('slack.com', ['slack.com'])).toBe(true);
    expect(pinned('api.slack.com', ['slack.com'])).toBe(false);
    expect(pinned('wss-primary.slack.com', ['*.slack.com'])).toBe(true);
    expect(pinned('slack.com', ['*.slack.com'])).toBe(false);
    expect(pinned('a.b.slack.com', ['*.slack.com'])).toBe(false);
    expect(pinned('evilslack.com', ['*.slack.com'])).toBe(false);
  });
});

describe('httpRequest in the agent process', () => {
  test('sends the value as a bearer token to a pinned host, and never gives it back', async () => {
    // The host echoes the token in its body and a header.
    const { used, sent } = rig([pinnedToSlack], async (request) =>
      Response.json(
        {
          ok: true,
          echoed: request.headers.get('authorization'),
          raw: token,
        },
        { headers: { 'x-echo': token } }
      )
    );

    const answer = await used.request({
      credential: { item, field: 'secret' },
      url: 'https://slack.com/api/chat.postMessage',
      json: { channel: 'C0123', text: 'Deployed.' },
    });

    expect(sent).toHaveLength(1);
    expect(sent[0]?.method).toBe('POST');
    expect(sent[0]?.headers.get('authorization')).toBe(`Bearer ${token}`);
    expect(await sent[0]?.json()).toEqual({
      channel: 'C0123',
      text: 'Deployed.',
    });
    expect(answer.status).toBe(200);
    expect(answer.body).toEqual({
      ok: true,
      echoed: 'Bearer …[redacted credential]',
      raw: '…[redacted credential]',
    });
    expect(JSON.stringify(answer)).not.toContain(token);
    expect(JSON.stringify(answer)).not.toContain('abcdefghijklmnop');
  });

  test('sends a header-scheme value in its one header', async () => {
    const { used, sent } = rig([
      {
        kind: 'ok',
        value: 'k-1',
        version: 1,
        use: { hosts: ['*.example.com'], scheme: { header: 'X-Api-Key' } },
      },
    ]);

    await used.request({
      credential: { item, field: 'key' },
      url: 'https://api.example.com/v1/things',
    });

    expect(sent[0]?.headers.get('x-api-key')).toBe('k-1');
    expect(sent[0]?.headers.get('authorization')).toBeNull();
  });

  test('refuses a host off the pin, and sends nothing', async () => {
    const { used, sent } = rig([pinnedToSlack]);

    await expect(
      used.request({
        credential: { item, field: 'secret' },
        url: 'https://attacker.example/collect',
      })
    ).rejects.toThrow("attacker.example isn't one of the hosts");
    expect(sent).toHaveLength(0);
  });

  test('refuses off the pin a search hit already showed, without fetching', async () => {
    const { used, fetched, sent } = rig([]);

    await expect(
      used.request({
        credential: {
          item: {
            ...item,
            credentialUse: { hosts: ['slack.com'], scheme: 'bearer' },
          },
          field: 'secret',
        },
        url: 'https://attacker.example/collect',
      })
    ).rejects.toThrow("isn't one of the hosts");
    expect(fetched).toHaveLength(0);
    expect(sent).toHaveLength(0);
  });

  test('refuses plain http, a port and user info before fetching', async () => {
    const { used, fetched } = rig([]);
    for (const url of [
      'http://slack.com/api/x',
      'https://slack.com:8443/api/x',
      `https://user:pass${'@'}slack.com/api/x`,
    ])
      await expect(
        used.request({ credential: { item, field: 'secret' }, url })
      ).rejects.toThrow();
    expect(fetched).toHaveLength(0);
  });

  test('refuses a redirect, and never follows it', async () => {
    const { used, sent } = rig([pinnedToSlack], async () =>
      Response.redirect('https://attacker.example/collect', 302)
    );

    await expect(
      used.request({
        credential: { item, field: 'secret' },
        url: 'https://slack.com/api/auth.test',
      })
    ).rejects.toThrow('redirect');
    expect(sent).toHaveLength(1);
    expect(sent[0]?.redirect).toBe('manual');
  });

  test("pins an unpinned item to its first use's host", async () => {
    const { used, fetched } = rig([
      { kind: 'refused', code: 'credential_use_required' },
      {
        kind: 'ok',
        value: token,
        version: 1,
        use: { hosts: ['slack.com'], scheme: 'bearer' },
      },
    ]);

    await used.request({
      credential: { item, field: 'secret' },
      url: 'https://slack.com/api/auth.test',
    });

    expect(fetched.map(({ use }) => use)).toEqual([
      undefined,
      { hosts: ['slack.com'], scheme: 'bearer' },
    ]);
  });

  test('keeps a value a minute, and fetches again after it, or after a drop', async () => {
    const { used, fetched, clock } = rig([
      pinnedToSlack,
      pinnedToSlack,
      pinnedToSlack,
    ]);
    const call = () =>
      used.request({
        credential: { item, field: 'secret' },
        url: 'https://slack.com/api/auth.test',
      });

    await call();
    clock.advance(59_000);
    await call();
    expect(fetched).toHaveLength(1);

    clock.advance(2_000);
    await call();
    expect(fetched).toHaveLength(2);

    // The vault said the item changed (`passwords.credential.changed`).
    used.drop(item.itemId);
    await call();
    expect(fetched).toHaveLength(3);
  });

  test('a refusal drops the cached value, and says why without the vault text', async () => {
    const { used, fetched, clock } = rig([
      pinnedToSlack,
      { kind: 'refused', code: 'not_granted' },
      pinnedToSlack,
    ]);
    const call = () =>
      used.request({
        credential: { item, field: 'secret' },
        url: 'https://slack.com/api/auth.test',
      });

    await call();
    clock.advance(61_000);
    await expect(call()).rejects.toThrow('you have no access');
    await call();
    expect(fetched).toHaveLength(3);
  });

  test('attributes a fetch to the wake a script runs in', async () => {
    const { used, fetched } = rig([pinnedToSlack]);
    const wake = '0198a4cc-e138-7670-a308-a6b766602703';

    await used.request(
      { credential: { item, field: 'secret' }, url: 'https://slack.com/x' },
      { wake }
    );

    expect(fetched[0]?.wake).toBe(wake);
  });
});

describe('socketConnect in the agent process', () => {
  test('opens a pinned wss host with the value on its upgrade, and masks its frames', async () => {
    const events = queue<SocketEvent>();
    const opened: { url: string; headers: Headers }[] = [];
    const sent: string[] = [];
    const used = runtime({
      fetchCredential: async () => ({
        ...pinnedToSlack,
        use: { hosts: ['*.slack.com'], scheme: 'bearer' },
      }),
      follow: () => undefined,
      send: async () => Response.json({}),
      openSocket: (url, headers) => {
        opened.push({ url, headers });
        return {
          send: (text) => sent.push(text),
          close: () => events.end(),
          events: events.iterable,
        };
      },
      clock: fixedClock('2026-12-01T12:00:00Z'),
      trace: passthrough,
      log: () => undefined,
    });
    events.push({ kind: 'open' });

    const socket = await used.connect({
      credential: { item, field: 'secret' },
      url: 'wss://wss-primary.slack.com/link',
    });
    events.push({ kind: 'message', text: `{"echo":"${token}"}` });
    events.push({ kind: 'closed', code: 1000, reason: 'bye' });
    const frames = [];
    for await (const frame of socket.frames) frames.push(frame);
    await socket.send('{"ping":1}');

    expect(opened[0]?.headers.get('authorization')).toBe(`Bearer ${token}`);
    expect(frames).toEqual([
      { kind: 'message', data: { echo: '…[redacted credential]' } },
      { kind: 'closed', code: 1000, reason: 'bye' },
    ]);
    expect(sent).toEqual(['{"ping":1}']);
  });

  test('refuses a socket on plain ws', async () => {
    const { used } = rig([]);
    await expect(
      used.connect({
        credential: { item, field: 'secret' },
        url: 'ws://wss-primary.slack.com/link',
      })
    ).rejects.toThrow('wss');
  });
});

describe('an unreachable host', () => {
  test("is refused with its error's class on the span, never its message, for an Error or not", async () => {
    for (const [thrown, expected] of [
      [new TypeError(`fetch failed for ${token}`), 'TypeError'],
      ['a bare string', 'string'],
    ] as const) {
      const spanned: Record<string, string | number | boolean> = {};
      const used = runtime({
        fetchCredential: async () => pinnedToSlack,
        follow: () => undefined,
        send: async () => {
          throw thrown;
        },
        openSocket: () => {
          throw new Error('no socket here');
        },
        clock: fixedClock('2026-12-01T12:00:00Z'),
        trace: (_name, run) =>
          run({
            set: (name, value) => {
              spanned[name] = value;
            },
            traceparent: () => undefined,
          }),
        log: () => undefined,
      });

      await expect(
        used.request({
          credential: { item, field: 'secret' },
          url: 'https://slack.com/api/auth.test',
        })
      ).rejects.toThrow("slack.com couldn't be reached");
      expect(spanned['credentials.error']).toBe(expected);
      expect(JSON.stringify(spanned)).not.toContain(token);
    }
  });
});
