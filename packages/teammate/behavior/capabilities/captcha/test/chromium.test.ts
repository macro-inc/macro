/**
 * A solve on a real Chromium, against local fixture pages and a stand-in
 * for the harness: what is sent, where the token goes, and what is observed.
 * Runs when `chromium` is on PATH (the agent's image has it).
 */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium, type Running } from '@macro-inc/muppet/utilities/browser';
import { passthrough, type Trace } from '../../../agent/claude.ts';
import { targetIdOf, withCurrentPage, withTargetPage } from '../page.ts';
import { solveOnPage } from '../solve.ts';
import { recaptchaTestKey, startFixture, turnstileTestKey } from './fixture.ts';

const available = Bun.which('chromium') !== null;
const port = 9438;
const endpoint = `http://127.0.0.1:${port}`;
const token = 'XXXX.DUMMY.TOKEN.XXXX';

let profile = '';
let running: Running | undefined;
/** What happens on the page while the stand-in harness "solves": nothing, unless a test sets it. */
let duringSolve: () => Promise<void> = () => Promise.resolve();
let ownerHasTakenOver = false;
const fixture = startFixture({
  solve: async () => {
    await duringSolve();
    return { outcome: 'solved', token, userAgent: null, taskId: 'task-1' };
  },
});

beforeAll(async () => {
  if (!available) return;
  profile = await mkdtemp(join(tmpdir(), 'captcha-browser-'));
  running = await chromium({ profile, port });
});

afterAll(async () => {
  fixture.stop();
  await running?.stop();
  if (profile !== '') await rm(profile, { recursive: true, force: true });
});

const open = (path: string) =>
  withCurrentPage(endpoint, async (page) => {
    await page.goto(`${fixture.origin}${path}`);
  });

/** The attributes each `captcha.apply` span was given, in order. */
const applied: Record<string, string | number | boolean>[] = [];
const trace: Trace = (name, run) => {
  const attributes: Record<string, string | number | boolean> = {};
  if (name === 'captcha.apply') applied.push(attributes);
  return run({
    set: (key, value) => {
      attributes[key] = value;
    },
    traceparent: () => undefined,
  });
};

/** Opens `path` with any request off the fixture's origin answered locally (a stand-in reCAPTCHA frame). */
const openOffline = (path: string) =>
  withCurrentPage(endpoint, async (page) => {
    await page.route(
      (url) => url.origin !== fixture.origin,
      (route) =>
        route.fulfill({ contentType: 'text/html', body: '<div>anchor</div>' })
    );
    await page.goto(`${fixture.origin}${path}`);
  });

const needs = {
  withPage: <Value>(use: Parameters<typeof withCurrentPage<Value>>[1]) =>
    withCurrentPage(endpoint, use),
  withTarget: <Value>(
    targetId: string,
    use: Parameters<typeof withCurrentPage<Value>>[1]
  ) => withTargetPage(endpoint, targetId, use),
  relay: { url: fixture.origin, token: 'relay-capability' },
  fetch: (request: Request) => fetch(request),
  trace,
  ownerDriving: () => Promise.resolve(ownerHasTakenOver),
};

test.skipIf(!available)(
  "Turnstile: sends only the challenge's parameters, puts the token in, and sees the page take it",
  async () => {
    await open('/turnstile?next=%2Fsecret-path');
    const outcome = await solveOnPage(needs, {
      solveId: 'solve-turnstile',
      runId: 'run-1',
    });
    expect(outcome).toEqual({ outcome: 'solved', evidence: 'challengeGone' });

    const sent = fixture.seen.at(-1);
    expect(sent).toEqual({
      path: '/brain/captcha/solve',
      authorization: 'Bearer relay-capability',
      run: 'run-1',
      body: {
        solveId: 'solve-turnstile',
        challenge: {
          kind: 'turnstile',
          siteKey: turnstileTestKey,
          action: 'login',
          pageUrl: `${fixture.origin}/turnstile`,
        },
      },
    });
    const filled = await withCurrentPage(endpoint, (page) =>
      page.evaluate(() => {
        const { document } = globalThis as unknown as {
          document: {
            body: { dataset: Record<string, string> };
            querySelector: (selector: string) => { value: string } | null;
          };
        };
        return {
          callback: document.body.dataset.token,
          field: document.querySelector('[name="cf-turnstile-response"]')
            ?.value,
        };
      })
    );
    expect(filled).toEqual({ callback: token, field: token });
  }
);

test.skipIf(!available)(
  "reCAPTCHA v2 with no callback: the token is in the form, and that's all it claims",
  async () => {
    await open('/recaptcha');
    const outcome = await solveOnPage(needs, {
      solveId: 'solve-recaptcha',
      runId: 'run-1',
    });
    expect(outcome).toEqual({ outcome: 'injected' });
    expect(fixture.seen.at(-1)?.body).toEqual({
      solveId: 'solve-recaptcha',
      challenge: {
        kind: 'recaptchaV2',
        siteKey: recaptchaTestKey,
        invisible: false,
        enterprise: false,
        pageUrl: `${fixture.origin}/recaptcha`,
      },
    });
  }
);

test.skipIf(!available)(
  "a dotted data-callback is called as a method of its object, keeping its 'this'",
  async () => {
    await open('/recaptcha-method-callback');
    await solveOnPage(needs, { solveId: 'solve-method', runId: 'run-1' });
    const seen = await withCurrentPage(endpoint, (page) =>
      page.evaluate(() => {
        const { document } = globalThis as unknown as {
          document: { body: { dataset: Record<string, string> } };
        };
        return { ...document.body.dataset };
      })
    );
    expect(seen).toEqual({ calledOn: 'contact-widget', token });
  }
);

test.skipIf(!available)(
  "a widget rendered from script gets its callback from reCAPTCHA's config, which enables the page's button",
  async () => {
    await open('/recaptcha-render-callback');
    const outcome = await solveOnPage(needs, {
      solveId: 'solve-render-callback',
      runId: 'run-1',
    });
    expect(outcome).toEqual({ outcome: 'injected' });
    const seen = await withCurrentPage(endpoint, (page) =>
      page.evaluate(() => {
        const { document } = globalThis as unknown as {
          document: {
            body: { dataset: Record<string, string> };
            getElementById: (id: string) => { disabled: boolean } | null;
          };
        };
        const { dataset } = document.body;
        return {
          token: dataset.token,
          calls: dataset.calls,
          response: dataset.response,
          wrongCallback: dataset.wrongCallback,
          continueDisabled: document.getElementById('continue')?.disabled,
        };
      })
    );
    expect(seen).toEqual({
      token,
      calls: '1',
      response: token,
      wrongCallback: undefined,
      continueDisabled: false,
    });
  }
);

test.skipIf(!available)(
  'an Enterprise widget rendered from script, found by its frame, gets its callback, which reads enterprise.getResponse',
  async () => {
    await openOffline('/recaptcha-enterprise-signup');
    const outcome = await solveOnPage(needs, {
      solveId: 'solve-enterprise-signup',
      runId: 'run-1',
    });
    expect(outcome).toEqual({ outcome: 'injected' });
    expect(fixture.seen.at(-1)?.body).toMatchObject({
      challenge: { kind: 'recaptchaV2', enterprise: true },
    });
    const seen = await withCurrentPage(endpoint, (page) =>
      page.evaluate(() => {
        const { document } = globalThis as unknown as {
          document: {
            body: { dataset: Record<string, string> };
            getElementById: (id: string) => { disabled: boolean } | null;
          };
        };
        const { dataset } = document.body;
        return {
          calls: dataset.calls,
          response: dataset.response,
          continueDisabled: document.getElementById('continue')?.disabled,
        };
      })
    );
    expect(seen).toEqual({
      calls: '1',
      response: token,
      continueDisabled: false,
    });
    expect(applied.at(-1)).toEqual({
      'captcha.enterprise': true,
      'captcha.fields_filled': 1,
      'captcha.callback': 'ran',
      'captcha.callback_from': 'config',
      'captcha.callbacks_found': 1,
      'captcha.execute_answered': false,
    });
  }
);

test.skipIf(!available)(
  'an interstitial and a plain page never reach the harness',
  async () => {
    const before = fixture.seen.length;
    await open('/interstitial');
    expect(
      await solveOnPage(needs, {
        solveId: 'solve-interstitial',
        runId: 'run-1',
      })
    ).toEqual({
      outcome: 'unsupported',
      provider: 'cloudflareChallenge',
    });
    await open('/plain');
    expect(
      await solveOnPage(needs, { solveId: 'solve-plain', runId: 'run-1' })
    ).toEqual({
      outcome: 'noChallenge',
    });
    expect(fixture.seen.length).toBe(before);
  }
);

test.skipIf(!available)(
  'a hash change during the solve is not taken for a navigation',
  async () => {
    await open('/recaptcha');
    duringSolve = () =>
      withCurrentPage(endpoint, async (page) => {
        await page.evaluate(() => {
          const { history } = globalThis as unknown as {
            history: {
              replaceState: (data: null, unused: string, url: string) => void;
            };
          };
          history.replaceState(null, '', '#step2');
        });
      });
    try {
      expect(
        await solveOnPage(needs, { solveId: 'solve-hash', runId: 'run-1' })
      ).toEqual({
        outcome: 'injected',
      });
    } finally {
      duringSolve = () => Promise.resolve();
    }
  }
);

test.skipIf(!available)(
  'the owner taking over during the solve stops it before the page is touched',
  async () => {
    await open('/turnstile');
    duringSolve = async () => {
      ownerHasTakenOver = true;
    };
    try {
      expect(
        await solveOnPage(needs, { solveId: 'solve-owner', runId: 'run-1' })
      ).toEqual({
        outcome: 'ownerDriving',
      });
      const field = await withCurrentPage(endpoint, (page) =>
        page.evaluate(() => {
          const { document } = globalThis as unknown as {
            document: {
              querySelector: (selector: string) => { value: string } | null;
            };
          };
          return document.querySelector('[name="cf-turnstile-response"]')
            ?.value;
        })
      );
      expect(field).toBe('');
    } finally {
      duringSolve = () => Promise.resolve();
      ownerHasTakenOver = false;
    }
  }
);

type PageScope = {
  document: {
    querySelector: (selector: string) => {
      value: string;
      setAttribute: (name: string, value: string) => void;
    } | null;
  };
  grecaptcha: { execute: () => Promise<string> };
};

test.skipIf(!available)(
  'a widget swapped during the solve is left alone: the token is for the old one',
  async () => {
    await open('/turnstile');
    duringSolve = () =>
      withCurrentPage(endpoint, async (page) => {
        await page.evaluate(() => {
          const { document } = globalThis as unknown as PageScope;
          document
            .querySelector('.cf-turnstile')
            ?.setAttribute('data-sitekey', '0x4AAAAAAAnewKey');
        });
      });
    try {
      expect(
        await solveOnPage(needs, { solveId: 'solve-swap', runId: 'run-1' })
      ).toEqual({
        outcome: 'pageChanged',
      });
    } finally {
      duringSolve = () => Promise.resolve();
    }
  }
);

test.skipIf(!available)(
  'a tab opened on the same page during the solve gets nothing: the token goes to the original tab',
  async () => {
    await open('/recaptcha');
    const original = await withCurrentPage(endpoint, targetIdOf);
    duringSolve = async () => {
      const { chromium: playwright } = await import('playwright-core');
      const browser = await playwright.connectOverCDP(endpoint);
      const [context] = browser.contexts();
      const second = await context?.newPage();
      await second?.goto(`${fixture.origin}/recaptcha`);
      await browser.close();
    };
    try {
      expect(
        await solveOnPage(needs, { solveId: 'solve-tabs', runId: 'run-1' })
      ).toEqual({
        outcome: 'injected',
      });
      const { chromium: playwright } = await import('playwright-core');
      const browser = await playwright.connectOverCDP(endpoint);
      const filled: Record<string, string | undefined> = {};
      for (const page of browser.contexts()[0]?.pages() ?? []) {
        if (!page.url().includes('/recaptcha')) continue;
        const id = await targetIdOf(page);
        filled[id === original ? 'original' : 'second'] = await page.evaluate(
          () => {
            const { document } = globalThis as unknown as PageScope;
            return document.querySelector('[name="g-recaptcha-response"]')
              ?.value;
          }
        );
        if (id !== original) await page.close();
      }
      await browser.close();
      expect(filled).toEqual({ original: token, second: '' });
    } finally {
      duringSolve = () => Promise.resolve();
    }
  }
);

test.skipIf(!available)(
  "reCAPTCHA v3: execute answers the token once, then the page's own again",
  async () => {
    await open('/recaptcha-v3');
    expect(
      await solveOnPage(needs, { solveId: 'solve-v3', runId: 'run-1' })
    ).toEqual({
      outcome: 'injected',
    });
    const answers = await withCurrentPage(endpoint, (page) =>
      page.evaluate(async () => {
        const { grecaptcha } = globalThis as unknown as PageScope;
        return [await grecaptcha.execute(), await grecaptcha.execute()];
      })
    );
    expect(answers).toEqual([token, 'page-own']);
  }
);

test.skipIf(!available)(
  "a page that rewrites its own built-ins so its widget looks gone after the token is still the token's page: injected, never solved",
  async () => {
    await open('/recaptcha-fakes-gone');
    const outcome = await solveOnPage(needs, {
      solveId: 'solve-fakes-gone',
      runId: 'run-1',
    });
    expect(outcome).toEqual({ outcome: 'injected' });
  }
);

test.skipIf(!available)(
  'a widget its own callback really removes is gone: solved',
  async () => {
    await open('/recaptcha-removed-by-callback');
    const outcome = await solveOnPage(needs, {
      solveId: 'solve-removed',
      runId: 'run-1',
    });
    expect(outcome).toEqual({ outcome: 'solved', evidence: 'challengeGone' });
  }
);

test.skipIf(!available)(
  "a field that drops every write holds no token, whatever the page's own scripts count: still challenged",
  async () => {
    await open('/recaptcha-field-drops-writes');
    const outcome = await solveOnPage(needs, {
      solveId: 'solve-drops-writes',
      runId: 'run-1',
    });
    expect(outcome).toEqual({ outcome: 'stillChallenged' });
  }
);

test.skipIf(!available)(
  'each isolated reading of a solve is a span with its time, and the solve counts them',
  async () => {
    await open('/recaptcha');
    const spans: {
      name: string;
      attributes: Record<string, string | number | boolean>;
    }[] = [];
    const trace: Trace = (name, run) => {
      const attributes: Record<string, string | number | boolean> = {};
      const span = { name, attributes };
      spans.push(span);
      return run({
        set: (key, value) => {
          span.attributes[key] = value;
        },
        traceparent: () => undefined,
      });
    };
    const outcome = await solveOnPage(
      { ...needs, trace },
      { solveId: 'solve-measured', runId: 'run-1' }
    );
    expect(outcome).toEqual({ outcome: 'injected' });
    const reads = spans.filter(({ name }) => name === 'captcha.read');
    expect(
      reads.map(({ attributes }) => attributes['captcha.read_of'])
    ).toEqual(['find', 'before', 'fields', 'after']);
    for (const { attributes } of reads)
      expect(typeof attributes['captcha.read_ms']).toBe('number');
    expect(
      spans.find(({ name }) => name === 'captcha.solve')?.attributes[
        'captcha.reads'
      ]
    ).toBe(4);
  }
);
