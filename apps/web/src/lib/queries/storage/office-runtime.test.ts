import { Blob } from 'node:buffer';
import { ThrownResultError } from '@core/util/result';
import type { OpenOfficeDocumentResponse } from '@service-storage/generated/schemas/openOfficeDocumentResponse';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// Prevent Node tests from pulling browser-only storage client dependencies.
vi.mock('@service-storage/util/downloadExportedDocument', () => ({
  downloadExportedDocument: vi.fn(),
}));
vi.mock('@core/util/fetchWithToken', () => ({
  fetchWithToken: vi.fn(),
}));

import {
  downloadOfficeExportWith,
  extractOfficeAssetSha256,
  fetchOfficeAssetBlobWith,
  isSafeInlineRasterImageType,
  openOfficeDocumentWith,
  parseRetryAfterMs,
  resolveSafeAssetBlobType,
  sanitizeInlineAssetContentType,
  sleepAbortable,
  uploadOfficeAssetWith,
  XLSM_MIME,
  XLSX_MIME,
} from './office-runtime';

const VALID_SHA = 'a'.repeat(64);
const BASE_HOST = 'https://storage.test';
const PNG_BYTES = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a]);

beforeEach(() => {
  vi.stubGlobal('Blob', Blob);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('extractOfficeAssetSha256', () => {
  it('extracts 64-hex sha256 from doc:<sha256> and raw sha256', () => {
    expect(extractOfficeAssetSha256(`doc:${VALID_SHA}`)).toBe(VALID_SHA);
    expect(extractOfficeAssetSha256(VALID_SHA)).toBe(VALID_SHA);
    expect(extractOfficeAssetSha256(`  doc:${VALID_SHA}  `)).toBe(VALID_SHA);
  });

  it.each([
    '',
    'doc:',
    `sfs:${VALID_SHA}`,
    'A'.repeat(64),
    'a'.repeat(63),
    'a'.repeat(65),
    '../etc/passwd',
    `doc:${'g'.repeat(64)}`,
  ])('rejects invalid office asset reference %j', (ref) => {
    expect(() => extractOfficeAssetSha256(ref)).toThrow(
      /invalid office asset/i
    );
  });
});

describe('inline asset content-type allowlist (XSS defense)', () => {
  it('allows canonical raster images and forces SVG/HTML/unknown types to application/octet-stream', () => {
    expect(sanitizeInlineAssetContentType('image/png; charset=utf-8')).toBe(
      'image/png'
    );
    expect(sanitizeInlineAssetContentType('IMAGE/JPEG')).toBe('image/jpeg');
    expect(isSafeInlineRasterImageType('image/webp')).toBe(true);

    for (const unsafe of [
      'image/svg+xml',
      'image/svg+xml; charset=utf-8',
      'text/html',
      'text/html; charset=utf-8',
      'application/xhtml+xml',
      'application/pdf',
      'application/javascript',
      '',
      undefined,
    ]) {
      expect(sanitizeInlineAssetContentType(unsafe)).toBe(
        'application/octet-stream'
      );
      expect(isSafeInlineRasterImageType(unsafe)).toBe(false);
    }
  });

  it('downgrades spoofed image/png metadata when fetched bytes are SVG or HTML', () => {
    const svgBytes = new TextEncoder().encode(
      '<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>'
    );
    const htmlBytes = new TextEncoder().encode('<html><body>xss</body></html>');

    expect(resolveSafeAssetBlobType('image/png', PNG_BYTES)).toBe('image/png');
    expect(resolveSafeAssetBlobType('image/png', svgBytes)).toBe(
      'application/octet-stream'
    );
    expect(resolveSafeAssetBlobType('image/jpeg', htmlBytes)).toBe(
      'application/octet-stream'
    );
  });
});

describe('parseRetryAfterMs and sleepAbortable', () => {
  it('parses delta-seconds clamped to [100, 5000] ms and HTTP dates', () => {
    expect(parseRetryAfterMs('2', 1_000, 0)).toBe(2_000);
    expect(parseRetryAfterMs('0', 1_000, 0)).toBe(100);
    expect(parseRetryAfterMs('30', 1_000, 0)).toBe(5_000);
    expect(parseRetryAfterMs(null, 750, 0)).toBe(750);
    expect(parseRetryAfterMs('not-a-date', 750, 0)).toBe(750);

    const now = Date.UTC(2026, 11, 13, 0, 0, 0);
    const futureDate = new Date(now + 2_000).toUTCString();
    expect(parseRetryAfterMs(futureDate, 1_000, now)).toBe(2_000);
  });

  it('rejects immediately when aborted while waiting', async () => {
    const controller = new AbortController();
    const waiting = sleepAbortable(60_000, controller.signal);
    controller.abort(new Error('cancelled'));
    await expect(waiting).rejects.toThrow('cancelled');
  });
});

describe('openOfficeDocumentWith', () => {
  const readyResponse: OpenOfficeDocumentResponse = {
    outcome: 'upgraded',
    format: 'xlsx',
    contentLocation: 'sync_service',
    stagedAssets: 2,
  };

  it('retries 409 with Retry-After header and returns upgraded response', async () => {
    let now = 1_000;
    const sleeps: number[] = [];
    let attempt = 0;

    const result = await openOfficeDocumentWith(
      'doc/123',
      {
        baseHost: BASE_HOST,
        now: () => now,
        sleep: async (ms) => {
          sleeps.push(ms);
          now += ms;
        },
        fetch: async (input, init) => {
          expect(input).toBe(`${BASE_HOST}/documents/doc%2F123/office/open`);
          expect(init?.method).toBe('POST');
          attempt += 1;
          if (attempt === 1) {
            const customErr = await init?.errorResponseHandler?.(
              new Response(JSON.stringify({ message: 'pending' }), {
                status: 409,
                headers: { 'Retry-After': '2' },
              })
            );
            return err(customErr ? [customErr] : []);
          }
          return ok(readyResponse);
        },
      },
      { timeoutMs: 10_000 }
    );

    expect(result).toEqual(readyResponse);
    expect(attempt).toBe(2);
    expect(sleeps).toEqual([2_000]);
  });

  it('does not retry a 409 without Retry-After (e.g. legacy room schema conflict)', async () => {
    let attempts = 0;
    const sleep = vi.fn(async () => {});

    await expect(
      openOfficeDocumentWith(
        'doc-legacy',
        {
          baseHost: BASE_HOST,
          now: () => 0,
          sleep,
          fetch: async (_input, init) => {
            attempts += 1;
            const customErr = await init?.errorResponseHandler?.(
              new Response(JSON.stringify({ message: 'legacy schema' }), {
                status: 409,
              })
            );
            return err(customErr ? [customErr] : []);
          },
        },
        { timeoutMs: 5_000 }
      )
    ).rejects.toBeInstanceOf(ThrownResultError);

    expect(attempts).toBe(1);
    expect(sleep).not.toHaveBeenCalled();
  });

  it('fails with CONFLICT when 409 Retry-After exceeds timeout', async () => {
    let now = 0;

    await expect(
      openOfficeDocumentWith(
        'doc-slow',
        {
          baseHost: BASE_HOST,
          now: () => now,
          sleep: async (ms) => {
            now += ms;
          },
          fetch: async (_input, init) => {
            const customErr = await init?.errorResponseHandler?.(
              new Response('', {
                status: 409,
                headers: { 'Retry-After': '1' },
              })
            );
            return err(customErr ? [customErr] : []);
          },
        },
        { timeoutMs: 2_000 }
      )
    ).rejects.toThrow(/timed out/i);
  });
});

describe('fetchOfficeAssetBlobWith and uploadOfficeAssetWith', () => {
  it('fetches authenticated asset bytes by parsed sha256 into a safe Blob and clamps SVG/HTML types', async () => {
    const calls: Array<{ input: RequestInfo; method?: string }> = [];

    const pngBlob = await fetchOfficeAssetBlobWith(
      'doc-1',
      `doc:${VALID_SHA}`,
      {
        baseHost: BASE_HOST,
        fetch: async (input, init) => {
          calls.push({ input, method: init?.method });
          return ok(PNG_BYTES);
        },
      },
      { contentType: 'image/png' }
    );

    expect(calls).toEqual([
      {
        input: `${BASE_HOST}/documents/doc-1/office/assets/${VALID_SHA}`,
        method: 'GET',
      },
    ]);
    expect(pngBlob.type).toBe('image/png');
    expect(new Uint8Array(await pngBlob.arrayBuffer())).toEqual(PNG_BYTES);

    const svgBytes = new TextEncoder().encode('<svg/>');
    const svgBlob = await fetchOfficeAssetBlobWith(
      'doc-1',
      `doc:${VALID_SHA}`,
      {
        baseHost: BASE_HOST,
        fetch: async () => ok(svgBytes),
      },
      { contentType: 'image/svg+xml' }
    );
    expect(svgBlob.type).toBe('application/octet-stream');

    const spoofedHtmlBlob = await fetchOfficeAssetBlobWith(
      'doc-1',
      `doc:${VALID_SHA}`,
      {
        baseHost: BASE_HOST,
        fetch: async () => ok(new TextEncoder().encode('<html/>')),
      },
      { contentType: 'image/png' }
    );
    expect(spoofedHtmlBlob.type).toBe('application/octet-stream');
  });

  it('uploads raw binary bytes with explicit Content-Type and rejects empty payloads', async () => {
    const payload = new Uint8Array([1, 2, 3, 4]);
    let seenHeaders: HeadersInit | undefined;
    let seenBody: BodyInit | null | undefined;

    const uploaded = await uploadOfficeAssetWith(
      'doc-1',
      payload,
      'image/png',
      {
        baseHost: BASE_HOST,
        fetch: async (input, init) => {
          expect(input).toBe(`${BASE_HOST}/documents/doc-1/office/assets`);
          expect(init?.method).toBe('POST');
          seenHeaders = init?.headers;
          seenBody = init?.body;
          return ok({
            blobRef: `doc:${VALID_SHA}`,
            sha256: VALID_SHA,
            contentType: 'image/png',
            byteLen: 4,
          });
        },
      }
    );

    expect(seenHeaders).toEqual({ 'Content-Type': 'image/png' });
    expect(seenBody).toBeInstanceOf(ArrayBuffer);
    expect(new Uint8Array(seenBody as ArrayBuffer)).toEqual(payload);
    expect(uploaded).toEqual({
      blobRef: `doc:${VALID_SHA}`,
      sha256: VALID_SHA,
      contentType: 'image/png',
      byteLen: 4,
    });

    await expect(
      uploadOfficeAssetWith('doc-1', new Uint8Array(), 'image/png', {
        baseHost: BASE_HOST,
        fetch: async () =>
          ok({
            blobRef: `doc:${VALID_SHA}`,
            sha256: VALID_SHA,
            contentType: 'image/png',
            byteLen: 0,
          }),
      })
    ).rejects.toThrow(/empty/i);
  });
});

describe('downloadOfficeExportWith', () => {
  it('preserves .xlsm and .xlsx filename extensions and retries transient 409 CONFLICT', async () => {
    let now = 0;
    let calls = 0;
    const bytes = new Uint8Array([0x50, 0x4b, 0x03, 0x04]);

    const xlsm = await downloadOfficeExportWith(
      'doc-xlsm',
      'Model',
      {
        now: () => now,
        sleep: async (ms) => {
          now += ms;
        },
        downloadExported: async () => {
          calls += 1;
          if (calls === 1) {
            throw new ThrownResultError([
              { code: 'CONFLICT', message: 'preparing' },
            ]);
          }
          return bytes;
        },
      },
      { fileType: 'xlsm', retryDelayMs: 500 }
    );

    expect(calls).toBe(2);
    expect(xlsm).toEqual({
      bytes,
      filename: 'Model.xlsm',
      mimeType: XLSM_MIME,
    });

    const xlsx = await downloadOfficeExportWith(
      'doc-xlsx',
      'Budget.xlsx',
      {
        now: () => 0,
        sleep: async () => {},
        downloadExported: async () => bytes,
      },
      { fileType: 'xlsx' }
    );
    expect(xlsx).toEqual({
      bytes,
      filename: 'Budget.xlsx',
      mimeType: XLSX_MIME,
    });
  });
});
