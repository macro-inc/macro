import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const browser = vi.hoisted(() => {
  const state: {
    hostResult: { ok: true } | { ok: false; reason: string };
    imageBytes: number;
    payloads: unknown[];
    evaluating: (() => void)[];
    hold: Promise<void> | undefined;
  } = {
    hostResult: { ok: true },
    imageBytes: 1000,
    payloads: [],
    evaluating: [],
    hold: undefined,
  };
  const page = {
    setDefaultTimeout: vi.fn(),
    setViewport: vi.fn(async () => {}),
    goto: vi.fn(async () => {}),
    waitForFunction: vi.fn(async () => {}),
    evaluate: vi.fn(async (_run: unknown, payload: unknown) => {
      state.payloads.push(payload);
      state.evaluating.shift()?.();
      await state.hold;
      return state.hostResult;
    }),
    screenshot: vi.fn(async () => new Uint8Array(state.imageBytes)),
  };
  const context = {
    newPage: async () => page,
    close: vi.fn(async () => {}),
  };
  return {
    state,
    page,
    context,
    browser: {
      createBrowserContext: async () => context,
      disconnect: async () => {},
    },
  };
});
vi.mock('@cloudflare/puppeteer', () => ({
  default: { connect: async () => browser.browser },
}));
vi.mock(
  '@cloudflare/puppeteer/internal/common/BrowserWebSocketTransport.js',
  () => ({
    BrowserWebSocketTransport: { create: async () => ({ close: () => {} }) },
  })
);
const { default: app } = await import('./artifact-preview');

const env = {
  INTERNAL_API_KEY: 'internal-key',
  ARTIFACT_RENDER_URL: 'https://app.test/app/artifact-render.html',
  CANVAS_RENDER_URL: 'https://app.test/app/canvas-render.html',
  CANVAS_BROWSER_URL: 'http://localhost:9222',
};
const body = {
  documentId: '0b4f1c2e-5d6a-4e7b-8c9d-0e1f2a3b4c5d',
  version: 3,
  frameUrl: 'https://frame.test/artifact#token=secret-content-token',
  credential: 'secret-bearer',
  ownDatabaseId: null,
};

beforeEach(() => {
  browser.state.hostResult = { ok: true };
  browser.state.imageBytes = 1000;
  browser.state.payloads = [];
  browser.state.evaluating = [];
  browser.state.hold = undefined;
  vi.clearAllMocks();
  vi.stubGlobal('fetch', async () =>
    Response.json({
      webSocketDebuggerUrl: 'ws://localhost:9222/devtools/browser/test',
    })
  );
});
afterEach(() => {
  vi.unstubAllGlobals();
});

describe('POST /artifact-preview', () => {
  it('rejects a request without the internal key', async () => {
    const response = await app.request(
      '/',
      { method: 'POST', body: JSON.stringify(body) },
      env
    );
    expect(response.status).toBe(401);
    expect(browser.page.goto).not.toHaveBeenCalled();
  });

  it('rejects a wrong internal key', async () => {
    const response = await app.request(
      '/',
      {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          'x-internal-auth-key': 'internal-kez',
        },
        body: JSON.stringify(body),
      },
      env
    );
    expect(response.status).toBe(401);
  });

  it('stays closed when no internal key is configured', async () => {
    const response = await app.request(
      '/',
      {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          'x-internal-auth-key': '',
        },
        body: JSON.stringify(body),
      },
      { ...env, INTERNAL_API_KEY: '' }
    );
    expect(response.status).toBe(401);
  });

  it('rejects a malformed body without echoing it', async () => {
    const response = await app.request(
      '/',
      {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          'x-internal-auth-key': 'internal-key',
        },
        body: JSON.stringify({
          ...body,
          frameUrl: 'javascript:alert(1)//secret-content-token',
        }),
      },
      env
    );
    expect(response.status).toBe(400);
    expect(await response.text()).not.toContain('secret');
    expect(browser.page.goto).not.toHaveBeenCalled();
  });

  it('screenshots the render host as a half-scale WebP', async () => {
    const response = await app.request(
      '/',
      {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          'x-internal-auth-key': 'internal-key',
        },
        body: JSON.stringify(body),
      },
      env
    );
    expect(response.status).toBe(200);
    expect(response.headers.get('content-type')).toBe('image/webp');
    expect((await response.arrayBuffer()).byteLength).toBe(1000);
    expect(browser.page.setViewport).toHaveBeenCalledWith({
      width: 1280,
      height: 800,
      deviceScaleFactor: 0.5,
    });
    expect(browser.page.goto).toHaveBeenCalledWith(
      'https://app.test/app/artifact-render.html',
      expect.anything()
    );
    expect(browser.state.payloads).toEqual([
      {
        documentId: '0b4f1c2e-5d6a-4e7b-8c9d-0e1f2a3b4c5d',
        frameUrl: 'https://frame.test/artifact#token=secret-content-token',
        credential: 'secret-bearer',
        ownDatabaseId: null,
      },
    ]);
    expect(browser.page.screenshot).toHaveBeenCalledWith({
      type: 'webp',
      quality: 80,
    });
    expect(browser.context.close).toHaveBeenCalledOnce();
  });

  it('answers 422 when the page never became ready', async () => {
    browser.state.hostResult = { ok: false, reason: 'timeout' };
    const response = await app.request(
      '/',
      {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          'x-internal-auth-key': 'internal-key',
        },
        body: JSON.stringify(body),
      },
      env
    );
    expect(response.status).toBe(422);
    expect(await response.json()).toEqual({ error: 'page_not_ready' });
    expect(browser.page.screenshot).not.toHaveBeenCalled();
  });

  it('refuses an image over 512 KiB', async () => {
    browser.state.imageBytes = 512 * 1024 + 1;
    const response = await app.request(
      '/',
      {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          'x-internal-auth-key': 'internal-key',
        },
        body: JSON.stringify(body),
      },
      env
    );
    expect(response.status).toBe(502);
  });

  it('answers 503 while every browser lease is rendering', async () => {
    const release = Promise.withResolvers<void>();
    const first = Promise.withResolvers<void>();
    const second = Promise.withResolvers<void>();
    browser.state.hold = release.promise;
    browser.state.evaluating = [first.resolve, second.resolve];
    const init = {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        'x-internal-auth-key': 'internal-key',
      },
      body: JSON.stringify(body),
    };
    const running = [app.request('/', init, env), app.request('/', init, env)];
    await first.promise;
    await second.promise;

    const busy = await app.request('/', init, env);
    expect(busy.status).toBe(503);

    release.resolve();
    expect((await Promise.all(running)).map((r) => r.status)).toEqual([
      200, 200,
    ]);
  });
});
