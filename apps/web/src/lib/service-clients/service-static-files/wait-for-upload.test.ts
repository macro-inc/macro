import { ThrownResultError } from '@core/util/result';
import { err, ok } from 'neverthrow';
import { describe, expect, it } from 'vitest';
import type { FileMetadata } from './generated/schemas/fileMetadata';
import { waitForStaticFileUpload } from './wait-for-upload';

function metadata(isUploaded: boolean): FileMetadata {
  return {
    content_type: 'image/png',
    file_id: 'file-1',
    file_name: 'logo.png',
    is_uploaded: isUploaded,
    last_accessed: '2026-12-08T00:00:00Z',
    owner_id: 'macro|user@example.com',
  };
}

describe('waitForStaticFileUpload', () => {
  it('retries transient 404 metadata misses and unuploaded states until uploaded', async () => {
    const responses = [
      err([{ code: 'NOT_FOUND' as const, message: 'Resource not found' }]),
      ok(metadata(false)),
      ok(metadata(true)),
    ];
    let calls = 0;
    const sleeps: number[] = [];

    await waitForStaticFileUpload('file-1', {
      getMetadata: async ({ file_id }) => {
        expect(file_id).toBe('file-1');
        return responses[calls++];
      },
      sleep: async (ms) => {
        sleeps.push(ms);
      },
    });

    expect(calls).toBe(3);
    expect(sleeps).toEqual([500, 500]);
  });

  it('returns immediately when the first metadata read is already uploaded', async () => {
    let calls = 0;
    const sleeps: number[] = [];

    await waitForStaticFileUpload('file-1', {
      getMetadata: async () => {
        calls += 1;
        return ok(metadata(true));
      },
      sleep: async (ms) => {
        sleeps.push(ms);
      },
    });

    expect(calls).toBe(1);
    expect(sleeps).toEqual([]);
  });

  it('fails immediately on authorization and server errors without retrying', async () => {
    for (const code of ['UNAUTHORIZED', 'FORBIDDEN', 'SERVER_ERROR'] as const) {
      let calls = 0;
      const sleeps: number[] = [];

      await expect(
        waitForStaticFileUpload('file-1', {
          getMetadata: async () => {
            calls += 1;
            return err([{ code, message: code }]);
          },
          sleep: async (ms) => {
            sleeps.push(ms);
          },
        })
      ).rejects.toBeInstanceOf(ThrownResultError);

      expect(calls).toBe(1);
      expect(sleeps).toEqual([]);
    }
  });

  it('times out after exhausting the bounded wait on persistent 404s', async () => {
    let calls = 0;
    const sleeps: number[] = [];

    await expect(
      waitForStaticFileUpload('file-1', {
        getMetadata: async () => {
          calls += 1;
          return err([
            { code: 'NOT_FOUND' as const, message: 'Resource not found' },
          ]);
        },
        sleep: async (ms) => {
          sleeps.push(ms);
        },
        maxAttempts: 3,
      })
    ).rejects.toThrow('Picture upload confirmation timed out');

    expect(calls).toBe(3);
    expect(sleeps).toEqual([500, 500]);
  });
});
