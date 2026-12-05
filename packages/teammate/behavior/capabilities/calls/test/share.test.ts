import { expect, test } from 'bun:test';
import { Room } from '@livekit/rtc-node';
import { passthrough } from '../../../agent/trace.ts';
import { type Transport, watchPages } from '../context/share-pages.ts';
import {
  callShare,
  type FrameFeed,
  latestFrameQueue,
  makeShare,
  type PageEvents,
  type SharePorts,
} from '../share.ts';
import { shareVerdict } from '../share-policy.ts';
import type { ShareNeeds } from '../types.ts';

/** Never connected: only handed from the call to its own `publish`. */
const room = new Room();

/** A turn of the event loop, so everything already queued runs. */
const turn = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

const field = (data: Readonly<Record<string, unknown>> | undefined): string => {
  const value = data?.reason ?? data?.rule ?? data?.host ?? '';
  return typeof value === 'string' ? value : '';
};

const setup = (
  needs: Partial<ShareNeeds> = {},
  ports: Partial<SharePorts> = {},
  open: readonly string[] = ['https://example.com/']
) => {
  const log: string[] = [];
  // What the browser's tabs report to the share's watch, once it is up.
  const tabs: { events?: PageEvents } = {};
  const feed: FrameFeed = {
    stop: async () => {
      log.push('feed-stop');
    },
    [Symbol.asyncIterator]: () => ({
      next: () => new Promise(() => {}),
      return: async () => ({ done: true, value: undefined }),
    }),
  };
  const share = callShare(
    {
      room: () => room,
      publish: async () => {
        log.push('publish');
        return {
          stop: async () => {
            log.push('unpublish');
          },
          stopped: new Promise(() => {}),
        };
      },
      say: async (line) => {
        log.push(`say:${line}`);
      },
      uninvited: false,
      emit: (name, data) => {
        log.push(`${name}:${field(data)}`);
      },
      ...needs,
    },
    {
      show: async (url) => {
        log.push(`show:${url}`);
      },
      pages: async (events) => {
        log.push('watch');
        tabs.events = events;
        return {
          open,
          stop: async () => {
            log.push('watch-stop');
          },
        };
      },
      ready: async () => {},
      frames: () => {
        log.push('frames');
        return feed;
      },
      trace: passthrough,
      ...ports,
    }
  );
  return { share, log, tabs };
};

/** A `show` that waits to be let through. */
const held = () => {
  const gate: { release: () => void } = { release: () => {} };
  const show = () =>
    new Promise<void>((resolve) => {
      gate.release = resolve;
    });
  return { gate, show };
};

test('the desktop as it is: said out loud before it publishes, and stopped with a line', async () => {
  const { share, log } = setup();
  expect(await share.tools.share_screen()).toBe(
    "Sharing your screen. It's already been said out loud: don't announce it again."
  );
  expect(log.indexOf("say:I'm sharing my screen.")).toBeLessThan(
    log.indexOf('publish')
  );
  expect(log.some((line) => line.startsWith('show:'))).toBe(false);
  expect(await share.tools.stop_share()).toBe('Stopped sharing.');
  expect(log).toContain('unpublish');
  expect(log).toContain('feed-stop');
  expect(log.at(-1)).toBe('say:Stopped sharing.');
});

test('with a url, the page is put in front in the browser before the capture starts', async () => {
  const { share, log } = setup();
  await share.tools.share_screen('https://example.com/a?b=1');
  expect(log.indexOf('show:https://example.com/a?b=1')).toBeLessThan(
    log.indexOf('frames')
  );
  expect(log).toContain('share.start:example.com');
});

test('the capture waits for the display to be ready', async () => {
  const gate: { release: () => void } = { release: () => {} };
  const { share, log } = setup(
    {},
    {
      ready: () =>
        new Promise<void>((resolve) => {
          gate.release = resolve;
        }),
    }
  );
  const starting = share.tools.share_screen();
  await turn();
  expect(log).not.toContain('frames');
  gate.release();
  expect(await starting).toStartWith('Sharing');
  expect(log).toContain('frames');
});

test('refused when the agent joined uninvited, and nothing opens', async () => {
  const { share, log } = setup({ uninvited: true });
  expect(await share.tools.share_screen('https://example.com/')).toBe(
    'Refused: uninvited.'
  );
  expect(log).toEqual(['share.refused:uninvited']);
});

test('the share policy: what may be on a shared screen, with no override', () => {
  const allowed = [
    ['https://example.com/a?b=1', 'example.com'],
    ['http://news.ycombinator.com/item?id=1', 'news.ycombinator.com'],
    ['https://macro.com/app/md/abc', 'macro.com'],
    ['https://github.com/macro-inc/macro/pull/1', 'github.com'],
    ['https://www.youtube.com/feed/subscriptions', 'www.youtube.com'],
    ['https://piano.example/keys', 'piano.example'],
    ['https://docs.google.com/document/d/1', 'docs.google.com'],
    ['https://8.8.8.8/', '8.8.8.8'],
    // Words deep in a path aren't pages: code, docs, a wiki.
    ['https://github.com/acme/app/tree/main/src/auth/login', 'github.com'],
    ['https://github.com/acme/app/tree/main/crates/email', 'github.com'],
    [
      'https://github.com/acme/app/blob/main/src/settings/keys.ts',
      'github.com',
    ],
    [
      'https://developers.google.com/identity/protocols/oauth2',
      'developers.google.com',
    ],
    ['https://en.wikipedia.org/wiki/Email', 'en.wikipedia.org'],
    ['https://example.com/discount-50%25-off', 'example.com'],
    ['https://security.googleblog.com/', 'security.googleblog.com'],
    ['about:blank', ''],
  ] as const;
  for (const [url, host] of allowed)
    expect([url, shareVerdict(url)]).toEqual([url, { ok: true, host }]);

  const blocked = [
    // Webmail, Macro's own mail view included, in any pane of a split.
    ['https://mail.google.com/mail/u/0/#inbox', 'mail', 'mail.google.com'],
    ['https://outlook.live.com/owa/', 'mail', 'outlook.live.com'],
    ['https://outlook.office.com/', 'mail', 'outlook.office.com'],
    ['https://mail.proton.me/u/0/inbox', 'mail', 'mail.proton.me'],
    ['https://app.fastmail.com/', 'mail', 'app.fastmail.com'],
    ['https://www.icloud.com/mail/', 'mail', 'www.icloud.com'],
    ['https://macro.com/app/mail', 'mail', 'macro.com'],
    ['https://macro.com/app/email/thread-1', 'mail', 'macro.com'],
    ['https://dev.macro.com/app/md/a/~/mail/thread-1', 'mail', 'dev.macro.com'],
    ['https://macro.com/app/#/mail', 'mail', 'macro.com'],
    // Password managers and vaults, Macro's passwords view included.
    ['https://macro.com/app/passwords', 'passwords', 'macro.com'],
    ['https://my.1password.com/vaults', 'passwords', 'my.1password.com'],
    ['https://vault.bitwarden.com/#/vault', 'passwords', 'vault.bitwarden.com'],
    ['https://lastpass.com/', 'passwords', 'lastpass.com'],
    ['https://passwords.google.com/', 'passwords', 'passwords.google.com'],
    [
      'https://dashboard.doppler.com/workplace',
      'passwords',
      'dashboard.doppler.com',
    ],
    [
      'https://console.aws.amazon.com/secretsmanager/secrets',
      'passwords',
      'console.aws.amazon.com',
    ],
    // Billing and payment pages.
    [
      'https://dashboard.stripe.com/payments',
      'billing',
      'dashboard.stripe.com',
    ],
    ['https://www.paypal.com/myaccount', 'billing', 'www.paypal.com'],
    ['https://pay.google.com/', 'billing', 'pay.google.com'],
    ['https://example.com/account/billing', 'billing', 'example.com'],
    ['https://shop.example/checkout?step=2', 'billing', 'shop.example'],
    ['https://example.com/invoices/42', 'billing', 'example.com'],
    // Login, key, token and security-settings pages.
    [
      'https://accounts.google.com/signin',
      'account-security',
      'accounts.google.com',
    ],
    [
      'https://login.microsoftonline.com/common',
      'account-security',
      'login.microsoftonline.com',
    ],
    ['https://example.com/login.php', 'account-security', 'example.com'],
    ['https://example.com/oauth/authorize', 'account-security', 'example.com'],
    ['https://github.com/settings/tokens', 'account-security', 'github.com'],
    ['https://github.com/settings/keys', 'account-security', 'github.com'],
    [
      'https://app.example/#/settings/security',
      'account-security',
      'app.example',
    ],
    [
      'https://platform.example/api-keys',
      'account-security',
      'platform.example',
    ],
    // A path can't be hidden by encoding it.
    ['https://example.com/%6C%6Fgin', 'account-security', 'example.com'],
    ['https://example.com/%252Flogin', 'account-security', 'example.com'],
    [
      'https://example.com/login;jsessionid=1',
      'account-security',
      'example.com',
    ],
    [
      'https://github.com/organizations/acme/settings/billing',
      'billing',
      'github.com',
    ],
    [
      'https://gitlab.com/-/user_settings/personal_access_tokens',
      'account-security',
      'gitlab.com',
    ],
    [
      'https://console.cloud.google.com/security/secret-manager',
      'passwords',
      'console.cloud.google.com',
    ],
    ['https://admin.google.com/', 'account-security', 'admin.google.com'],
    ['http://localhost../', 'private-host', 'localhost'],
    // Private, loopback and link-local hosts.
    ['http://localhost:3000/', 'private-host', 'localhost'],
    ['http://127.0.0.1/', 'private-host', '127.0.0.1'],
    ['http://2130706433/', 'private-host', '127.0.0.1'],
    ['http://0x7f.1/', 'private-host', '127.0.0.1'],
    ['http://[::1]/', 'private-host', '::1'],
    [
      'http://169.254.169.254/latest/meta-data',
      'private-host',
      '169.254.169.254',
    ],
    ['http://10.0.0.5/', 'private-host', '10.0.0.5'],
    ['http://192.168.1.1/', 'private-host', '192.168.1.1'],
    ['http://172.20.0.1/', 'private-host', '172.20.0.1'],
    ['http://100.100.1.1/', 'private-host', '100.100.1.1'],
    ['http://metadata/computeMetadata', 'private-host', 'metadata'],
    ['http://app.localhost/', 'private-host', 'app.localhost'],
    ['https://box.tail1234.ts.net/', 'private-host', 'box.tail1234.ts.net'],
    ['http://127.0.0.1.nip.io/', 'private-host', '127.0.0.1.nip.io'],
    ['https://printer.local./', 'private-host', 'printer.local'],
    // Not the web.
    ['file:///etc/passwd', 'scheme', ''],
    ['chrome://settings/passwords', 'scheme', ''],
    ['javascript:alert(1)', 'scheme', ''],
    ['data:text/html,hi', 'scheme', ''],
    ['https://user:secret@example.com/', 'credentials', 'example.com'],
    ['not a url', 'invalid-url', ''],
  ] as const;
  for (const [url, rule, host] of blocked)
    expect([url, shareVerdict(url)]).toEqual([url, { ok: false, rule, host }]);
});

test('a blocked url is refused before anything opens, with the host said by code', async () => {
  const { share, log } = setup();
  expect(
    await share.tools.share_screen('https://mail.google.com/mail/u/0/')
  ).toBe(
    "Refused: mail (mail.google.com). It's already been said out loud: don't say it again."
  );
  expect(log).toEqual([
    'share.refused:mail',
    "say:I can't show mail.google.com on a call, so I'm not sharing my screen.",
  ]);
});

test('a page with no host is said as "that page"', async () => {
  const { share, log } = setup();
  expect(await share.tools.share_screen('file:///etc/passwd')).toStartWith(
    'Refused: scheme (that page).'
  );
  expect(log).toContain(
    "say:I can't show that page on a call, so I'm not sharing my screen."
  );
});

test('a blocked page open in any tab refuses the share before the capture starts', async () => {
  const { share, log } = setup({}, {}, [
    'https://example.com/',
    'https://macro.com/app/passwords',
  ]);
  expect(await share.tools.share_screen()).toStartWith(
    'Refused: a tab is open on macro.com (passwords); close it first.'
  );
  expect(log).toEqual([
    'watch',
    'watch-stop',
    'share.refused:passwords',
    "say:I can't show macro.com on a call, so I'm not sharing my screen.",
  ]);
});

test('a url that lands on a blocked page (a redirect to a login) is refused before the capture', async () => {
  const { share, log } = setup({}, {}, ['https://accounts.google.com/signin']);
  expect(
    await share.tools.share_screen('https://drive.google.com/file/1')
  ).toStartWith('Refused: a tab is open on accounts.google.com');
  expect(log).toContain('show:https://drive.google.com/file/1');
  expect(log).not.toContain('frames');
});

test('a tab going to a blocked page stops the share, with the host said in place of "Stopped sharing."', async () => {
  const { share, log, tabs } = setup();
  await share.tools.share_screen('https://example.com/');
  tabs.events?.moved('https://example.com/other');
  expect(log).not.toContain('share.blocked:mail');

  tabs.events?.moved('https://macro.com/app/md/a/~/mail/thread-1');
  // At once: the capture stops before anything else runs.
  expect(log).toContain('feed-stop');
  await turn();
  expect(log).toContain('share.blocked:mail');
  expect(log).toContain('share.stop:blocked');
  expect(log).toContain('unpublish');
  expect(log).toContain('watch-stop');
  expect(log.at(-1)).toBe(
    "say:I stopped sharing: macro.com can't be shown on a call."
  );
  expect(log).not.toContain('say:Stopped sharing.');

  // The stopped share's watch no longer counts.
  const said = log.length;
  tabs.events?.moved('https://mail.google.com/');
  await turn();
  expect(log.length).toBe(said);
});

test('a tab going to a blocked page while the share starts ends the start', async () => {
  const gate: { release: () => void } = { release: () => {} };
  const { share, log, tabs } = setup(
    {},
    {
      ready: () =>
        new Promise<void>((resolve) => {
          gate.release = resolve;
        }),
    }
  );
  const starting = share.tools.share_screen();
  await turn();
  tabs.events?.moved('https://dashboard.stripe.com/');
  gate.release();
  expect(await starting).toBe(
    "Refused: billing (dashboard.stripe.com). It's already been said out loud: don't say it again."
  );
  expect(log).not.toContain('frames');
  expect(log).not.toContain('publish');
  expect(log).toContain(
    "say:I stopped sharing: dashboard.stripe.com can't be shown on a call."
  );
});

test('a tab going to a blocked page while publishing leaves nothing published', async () => {
  const gate: { release: () => void } = { release: () => {} };
  const tabs: { events?: PageEvents } = {};
  const log: string[] = [];
  const { share, log: shared } = setup(
    {
      publish: async () => {
        log.push('publish');
        await new Promise<void>((resolve) => {
          gate.release = resolve;
        });
        return {
          stop: async () => {
            log.push('unpublish');
          },
          stopped: new Promise(() => {}),
        };
      },
    },
    {
      pages: async (events) => {
        tabs.events = events;
        return { open: [], stop: async () => {} };
      },
    }
  );
  const starting = share.tools.share_screen();
  for (let i = 0; i < 5 && !log.includes('publish'); i++) await turn();
  tabs.events?.moved('https://mail.google.com/');
  gate.release();
  expect(await starting).toStartWith('Refused: mail (mail.google.com).');
  expect(log).toEqual(['publish', 'unpublish']);

  // Nothing is left to stop, so nothing more is said.
  const said = shared.length;
  await share.tools.stop_share();
  expect(shared.length).toBe(said);
});

test('a lost page watch stops the share: nothing would be checked', async () => {
  const { share, log, tabs } = setup();
  await share.tools.share_screen();
  tabs.events?.lost(new Error('closed'));
  await turn();
  expect(log).toContain('share.watch-lost:');
  expect(log).toContain('share.stop:watch-lost');
  expect(log.at(-1)).toBe('say:Stopped sharing.');
});

test('a blocked navigation is a screen.share_blocked span with its host and rule', async () => {
  const spans: Record<string, Record<string, unknown>> = {};
  const { share, tabs } = setup(
    {},
    {
      trace: (name, run) => {
        const fields: Record<string, unknown> = {};
        spans[name] = fields;
        return run({
          set: (key, value) => {
            fields[key] = value;
          },
          traceparent: () => undefined,
        });
      },
    }
  );
  await share.tools.share_screen();
  tabs.events?.moved('https://github.com/settings/tokens');
  await turn();
  expect(spans['screen.share_blocked']).toEqual({
    'share.host': 'github.com',
    'share.rule': 'account-security',
  });
});

/** A DevTools connection that records what is sent and lets a test speak for the browser. */
const fakeTransport = () => {
  const state: {
    receive?: (text: string) => void;
    closed?: (error: unknown) => void;
  } = {};
  const sent: string[] = [];
  const log: string[] = [];
  const transport: Transport = {
    send: (text) => {
      sent.push(text);
    },
    close: () => {
      log.push('close');
    },
    onMessage: (receive) => {
      state.receive = receive;
    },
    onClose: (closed) => {
      state.closed = closed;
    },
  };
  const browser = (message: unknown) =>
    state.receive?.(JSON.stringify(message));
  const target = (
    method: string,
    targetId: string,
    url: string,
    type = 'page'
  ) => browser({ method, params: { targetInfo: { targetId, type, url } } });
  return { transport, sent, log, browser, target, state };
};

test('the page watch: tabs open at the start, then every new url a tab goes to', async () => {
  const fake = fakeTransport();
  const moved: string[] = [];
  const lost: unknown[] = [];
  const watching = watchPages(fake.transport, {
    moved: (url) => moved.push(url),
    lost: (error) => lost.push(error),
  });
  expect(JSON.parse(fake.sent[0] ?? '')).toEqual({
    id: 1,
    method: 'Target.setDiscoverTargets',
    params: { discover: true },
  });
  fake.target('Target.targetCreated', 'a', 'https://example.com/');
  fake.target('Target.targetCreated', 'b', 'https://macro.com/app/passwords');
  fake.target(
    'Target.targetCreated',
    'u',
    'chrome://omnibox-popup.top-chrome/',
    'browser_ui'
  );
  fake.target('Target.targetCreated', 'c', '');
  fake.browser({ id: 1, result: {} });
  const watch = await watching;
  expect(watch.open).toEqual([
    'https://example.com/',
    'https://macro.com/app/passwords',
  ]);

  // A navigation, a route change inside the page, a title change (same url), a new tab.
  fake.target('Target.targetInfoChanged', 'a', 'https://example.com/next');
  fake.target('Target.targetInfoChanged', 'a', 'https://example.com/next#mail');
  fake.target('Target.targetInfoChanged', 'a', 'https://example.com/next#mail');
  fake.target('Target.targetInfoChanged', 'c', 'https://mail.google.com/');
  fake.target('Target.targetInfoChanged', 'u', 'chrome://x/', 'browser_ui');
  expect(moved).toEqual([
    'https://example.com/next',
    'https://example.com/next#mail',
    'https://mail.google.com/',
  ]);

  fake.state.closed?.(new Error('closed'));
  expect(lost).toHaveLength(1);
});

test('a stopped page watch closes its connection and reports no loss', async () => {
  const fake = fakeTransport();
  const lost: unknown[] = [];
  const watching = watchPages(fake.transport, {
    moved: () => {},
    lost: (error) => lost.push(error),
  });
  fake.browser({ id: 1, result: {} });
  const watch = await watching;
  await watch.stop();
  fake.state.closed?.(new Error('closed'));
  expect(fake.log).toEqual(['close']);
  expect(lost).toEqual([]);
});

test('a page watch the browser refuses, or that closes before it answers, fails and closes', async () => {
  const refused = fakeTransport();
  const watching = watchPages(refused.transport, {
    moved: () => {},
    lost: () => {},
  });
  refused.browser({ id: 1, error: { message: 'Not allowed' } });
  await expect(watching).rejects.toThrow('Not allowed');
  expect(refused.log).toEqual(['close']);

  const closed = fakeTransport();
  const closing = watchPages(closed.transport, {
    moved: () => {},
    lost: () => {},
  });
  closed.state.closed?.(new Error('gone'));
  await expect(closing).rejects.toThrow('gone');
  expect(closed.log).toEqual(['close']);
});

test('stopping without a share says nothing', async () => {
  const { share, log } = setup();
  expect(await share.tools.stop_share()).toBe('Stopped sharing.');
  expect(log).toEqual([]);
});

test('the call ending stops the share without saying so', async () => {
  const { share, log } = setup();
  await share.tools.share_screen();
  await share.stop();
  expect(log).toContain('share.stop:call-end');
  expect(log).toContain('feed-stop');
  expect(log).not.toContain('say:Stopped sharing.');
});

test('the publication ending stops the share', async () => {
  const ended: { now: () => void } = { now: () => {} };
  const { share, log } = setup({
    publish: async () => ({
      stop: async () => {},
      stopped: new Promise<void>((resolve) => {
        ended.now = resolve;
      }),
    }),
  });
  await share.tools.share_screen();
  ended.now();
  await turn();
  expect(log).toContain('share.stop:publication-ended');
  expect(log).toContain('feed-stop');
});

test('a stop while the page is being put in front abandons the start', async () => {
  const { gate, show } = held();
  const { share, log } = setup({}, { show });
  const starting = share.tools.share_screen('https://example.com');
  await turn();
  await share.stop();
  gate.release();
  expect(await starting).toContain('start-failed');
  expect(log).not.toContain('frames');
  expect(log).not.toContain('publish');
});

test('latest frame queue drops old frames and releases a parked next on stop', async () => {
  const queue = latestFrameQueue(2, 2);
  const frames = queue[Symbol.asyncIterator]();
  queue.push(new Uint8Array([1]));
  queue.push(new Uint8Array([2]));
  const newest = await frames.next();
  expect(newest.done === true ? undefined : newest.value.data[0]).toBe(2);
  const parked = frames.next();
  await frames.return?.();
  expect((await parked).done).toBe(true);
});

test('one share starts at a time', async () => {
  const { gate, show } = held();
  const { share } = setup({}, { show });
  const first = share.tools.share_screen('https://example.com');
  expect(await share.tools.share_screen()).toContain('already-sharing');
  gate.release();
  await first;
  await share.stop();
});

test('each failed start releases what it acquired', async () => {
  const failing = (what: string) => async () => {
    throw new Error(what);
  };
  for (const failed of ['show', 'frames', 'say', 'publish']) {
    const { share, log } =
      failed === 'show'
        ? setup({}, { show: failing('show') })
        : failed === 'frames'
          ? setup(
              {},
              {
                frames: () => {
                  throw new Error('frames');
                },
              }
            )
          : failed === 'say'
            ? setup({ say: failing('say') })
            : setup({ publish: failing('publish') });
    expect(await share.tools.share_screen('https://example.com')).toContain(
      'start-failed'
    );
    if (failed === 'say' || failed === 'publish')
      expect(log).toContain('feed-stop');
    expect(log).not.toContain('unpublish');
  }
});

test('a share is a screen.share span with its host and whether it went up, never the path', async () => {
  const fields: Record<string, unknown> = {};
  const names: string[] = [];
  const { share } = setup(
    { uninvited: true },
    {
      trace: (name, run) => {
        names.push(name);
        return run({
          set: (key, value) => {
            fields[key] = value;
          },
          traceparent: () => undefined,
        });
      },
    }
  );
  await share.tools.share_screen('https://example.com/a?token=x');
  expect(names).toEqual(['screen.share']);
  expect(fields).toEqual({
    'share.host': 'example.com',
    'share.started': false,
  });
});

test('every call gets its own sharing from the same ports', async () => {
  const log: string[] = [];
  const make = makeShare({
    show: async () => {},
    pages: async () => ({ open: [], stop: async () => {} }),
    ready: async () => {},
    frames: () => {
      throw new Error('frames');
    },
    trace: passthrough,
  });
  const share = make({
    room: () => room,
    publish: async () => {
      throw new Error('unused');
    },
    say: async () => {},
    uninvited: true,
    emit: (name) => {
      log.push(name);
    },
  });
  expect(await share.tools.share_screen('https://example.com/')).toBe(
    'Refused: uninvited.'
  );
  expect(log).toEqual(['share.refused']);
});

/** A sound port that logs what it's asked, and fails when told to. */
const sound = (log: string[], fails = false): SharePorts['sound'] => {
  return async (given) => {
    expect(given).toBe(room);
    if (fails) throw new Error('no sink');
    log.push('sound');
    return {
      stop: async () => {
        log.push('sound-stop');
      },
    };
  };
};

test("a share sends the desktop's sound, and stopping stops it", async () => {
  const log: string[] = [];
  const { share, log: shared } = setup({}, { sound: sound(log) });
  expect(
    await share.tools.share_screen('https://www.youtube.com/')
  ).toStartWith('Sharing');
  expect(log).toEqual(['sound']);
  expect(shared).toContain('share.start:www.youtube.com');
  await share.tools.stop_share();
  expect(log).toEqual(['sound', 'sound-stop']);
  // Once: a second stop has nothing left to stop.
  await share.stop();
  expect(log).toEqual(['sound', 'sound-stop']);
});

test('a share whose sound fails still shows the screen', async () => {
  const log: string[] = [];
  const { share, log: shared } = setup({}, { sound: sound(log, true) });
  expect(await share.tools.share_screen('https://example.com/')).toStartWith(
    'Sharing'
  );
  expect(shared).toContain('share.sound-failed:');
  expect(shared).toContain('share.start:example.com');
  await share.stop();
  expect(shared).toContain('unpublish');
});

test('sound that arrives after the share was stopped is stopped at once', async () => {
  const log: string[] = [];
  const gate: { open: () => void } = { open: () => {} };
  const { share } = setup(
    {},
    {
      sound: async () => {
        await new Promise<void>((resolve) => {
          gate.open = resolve;
        });
        log.push('sound');
        return {
          stop: async () => {
            log.push('sound-stop');
          },
        };
      },
    }
  );
  const starting = share.tools.share_screen('https://example.com/');
  for (let i = 0; i < 20; i++) await turn();
  await share.tools.stop_share();
  gate.open();
  expect(await starting).toStartWith('Refused');
  expect(log).toEqual(['sound', 'sound-stop']);
});
