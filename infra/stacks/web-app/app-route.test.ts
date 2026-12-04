import { afterEach, describe, expect, mock, spyOn, test } from 'bun:test';
import * as fs from 'node:fs';
import { fileURLToPath } from 'node:url';

const readFileSync = fs.readFileSync;
const templatePath = fileURLToPath(
  new URL('./appRouteLambda/index.html', import.meta.url)
);
mock.module('fs', () => ({
  ...fs,
  readFileSync: (...args: Parameters<typeof readFileSync>) =>
    args[0] === templatePath
      ? '<html><head></head><body>fixture</body></html>'
      : Reflect.apply(readFileSync, fs, args),
}));
const { handler } = await import('./appRouteLambda/index.mjs');
afterEach(() => mock.restore());

describe('app entry HTML cache headers', () => {
  test('channel entry HTML cannot be cached as an immutable asset', async () => {
    const response = await handler({
      rawPath: '/app/channel/test-channel',
      requestContext: { http: { path: '/app/channel/test-channel' } },
    });
    expect(response).toMatchObject({
      statusCode: '200',
      headers: { 'Cache-Control': 'no-store' },
    });
  });

  test('file-route errors are non-cacheable', async () => {
    const response = await handler({ rawPath: '/app/missing.js' });
    expect(response).toMatchObject({
      statusCode: '404',
      headers: { 'Cache-Control': 'no-store' },
    });
  });

  test('successful document previews keep HTML non-cacheable', async () => {
    spyOn(globalThis, 'fetch').mockResolvedValue(
      new Response(
        JSON.stringify({ previews: [{ document_name: 'Document' }] })
      )
    );
    const response = await handler({
      rawPath: '/app/md/test-document',
      requestContext: { http: { path: '/app/md/test-document' } },
    });
    expect(response).toMatchObject({
      statusCode: '200',
      headers: { 'Cache-Control': 'no-store' },
    });
  });

  test('fallback HTML remains non-cacheable when the preview service fails', async () => {
    spyOn(globalThis, 'fetch').mockRejectedValue(
      new Error('preview unavailable')
    );
    spyOn(console, 'error').mockImplementation(() => {});
    const response = await handler({
      rawPath: '/app/md/test-document',
      requestContext: { http: { path: '/app/md/test-document' } },
    });
    expect(response).toMatchObject({
      statusCode: '200',
      headers: { 'Cache-Control': 'no-store' },
    });
  });
});

describe('app entry HTML title', () => {
  test.each([
    '/app/book/d86922eb-10ed-5d11-9d85-9a3ade6be01d/booking-link',
    '/app/booking/01a2326f-0483-7b41-bf9d-211efcedbe28',
  ])(
    'booking route %s keeps the default title without a preview lookup',
    async (path) => {
      const fetchSpy = spyOn(globalThis, 'fetch');
      const response = await handler({
        rawPath: path,
        requestContext: { http: { path } },
      });
      expect(fetchSpy).not.toHaveBeenCalled();
      expect(response.statusCode).toBe('200');
      expect(response.body).toContain(
        '<title data-sm="">Macro - AI Workspace</title>'
      );
    }
  );

  test('a document name is used literally in the title', async () => {
    spyOn(globalThis, 'fetch').mockResolvedValue(
      new Response(
        JSON.stringify({ previews: [{ document_name: "Q$'s $& plan" }] })
      )
    );
    const response = await handler({
      rawPath: '/app/md/test-document',
      requestContext: { http: { path: '/app/md/test-document' } },
    });
    expect(response.body).toBe(
      '<html><head><title data-sm="">Macro - Q$\'s $&amp; plan</title></head><body>fixture</body></html>'
    );
  });

  test('a stalled preview service still gets the app HTML before the function times out', async () => {
    const timeout = AbortSignal.timeout.bind(AbortSignal);
    const timeoutSpy = spyOn(AbortSignal, 'timeout').mockImplementation(() =>
      timeout(10)
    );
    spyOn(globalThis, 'fetch').mockImplementation(
      (_url, init) =>
        new Promise((_resolve, reject) => {
          init?.signal?.addEventListener('abort', () =>
            reject(init.signal?.reason)
          );
        })
    );
    spyOn(console, 'error').mockImplementation(() => {});
    const response = await handler({
      rawPath: '/app/md/test-document',
      requestContext: { http: { path: '/app/md/test-document' } },
    });
    expect(timeoutSpy.mock.calls[0]?.[0]).toBeLessThan(3000);
    expect(response).toMatchObject({
      statusCode: '200',
      body: '<html><head></head><body>fixture</body></html>',
    });
  });
});
