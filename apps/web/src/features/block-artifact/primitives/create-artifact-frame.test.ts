import type { ArtifactViewResponse } from '@service-storage/generated/schemas/artifactViewResponse';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createArtifactFrame } from './create-artifact-frame';

const DOCUMENT = '0190f5a0-0000-7000-8000-000000000001';
const FRAME = `https://frame.artifacts.example.com/${DOCUMENT}?v=3#page`;

function view(token: string, expiresAt: string): ArtifactViewResponse {
  return {
    frameUrl: FRAME,
    pageUrl: `https://${DOCUMENT}.artifacts.example.com/t/${token}/index.html`,
    token,
    expiresAt,
    version: 3,
  };
}

describe('createArtifactFrame', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-11-30T12:00:00Z'));
  });
  afterEach(() => vi.useRealTimers());

  it('renews the token in place, for the version it shows', async () => {
    const fetchView = vi
      .fn()
      .mockResolvedValueOnce(view('first', '2026-11-30T12:05:00Z'))
      .mockResolvedValueOnce(view('second', '2026-11-30T12:08:00Z'));
    const posted: unknown[] = [];
    const frameWindow = {
      postMessage: (message: unknown) => posted.push(message),
    } as unknown as Window;

    await createRoot(async (dispose) => {
      const [theme] = createSignal<'light' | 'dark'>('dark');
      const frame = createArtifactFrame({
        documentId: () => DOCUMENT,
        version: () => undefined,
        scene: () => undefined,
        theme,
        fetchView,
      });
      await vi.waitFor(() => expect(frame.src()).toBeDefined());
      const src = frame.src();
      expect(new URL(src ?? '').searchParams.get('theme')).toBe('dark');

      frame.attach(frameWindow);
      expect(posted).toEqual([
        { type: 'macro:frame:theme', theme: 'dark', tokens: {} },
      ]);

      await vi.advanceTimersByTimeAsync(180_000);
      expect(fetchView).toHaveBeenLastCalledWith(DOCUMENT, 3, undefined);
      expect(posted).toContainEqual({
        type: 'macro:frame:token',
        token: 'second',
      });
      expect(frame.src()).toBe(src);
      dispose();
    });
  });

  it('reloads on a newer current version instead of renewing in place', async () => {
    const newer: ArtifactViewResponse = {
      frameUrl: `https://frame.artifacts.example.com/${DOCUMENT}?v=4#page`,
      pageUrl: `https://${DOCUMENT}.artifacts.example.com/t/second/index.html`,
      token: 'second',
      expiresAt: '2026-11-30T12:08:00Z',
      version: 4,
    };
    const fetchView = vi
      .fn()
      .mockResolvedValueOnce(view('first', '2026-11-30T12:05:00Z'))
      .mockResolvedValueOnce(newer);
    const posted: unknown[] = [];
    const frameWindow = {
      postMessage: (message: unknown) => posted.push(message),
    } as unknown as Window;

    await createRoot(async (dispose) => {
      const frame = createArtifactFrame({
        documentId: () => DOCUMENT,
        version: () => undefined,
        scene: () => undefined,
        theme: () => 'light',
        fetchView,
        followCurrentVersion: true,
      });
      await vi.waitFor(() => expect(frame.src()).toBeDefined());
      frame.attach(frameWindow);
      posted.length = 0;

      await vi.advanceTimersByTimeAsync(180_000);
      expect(fetchView).toHaveBeenLastCalledWith(
        DOCUMENT,
        undefined,
        undefined
      );
      expect(posted).toEqual([]);
      expect(frame.version()).toBe(4);
      expect(new URL(frame.src() ?? '').searchParams.get('v')).toBe('4');
      dispose();
    });
  });

  it('sends the theme tokens when they change and when the page is ready', async () => {
    const fetchView = vi
      .fn()
      .mockResolvedValueOnce(view('first', '2026-11-30T12:05:00Z'));
    const posted: unknown[] = [];
    const frameWindow = {
      postMessage: (message: unknown) => posted.push(message),
    } as unknown as Window;

    await createRoot(async (dispose) => {
      const [tokens, setTokens] = createSignal<Record<string, string>>({
        '--color-ink': '#111',
      });
      const frame = createArtifactFrame({
        documentId: () => DOCUMENT,
        version: () => undefined,
        scene: () => undefined,
        theme: () => 'light',
        themeTokens: tokens,
        fetchView,
      });
      await vi.waitFor(() => expect(frame.src()).toBeDefined());
      frame.attach(frameWindow);

      setTokens({ '--color-ink': '#222' });
      window.dispatchEvent(
        new MessageEvent('message', {
          source: frameWindow as unknown as MessageEventSource,
          origin: 'https://frame.artifacts.example.com',
          data: {
            type: 'macro:frame:page',
            message: { type: 'macro:ready', runtime: '2' },
          },
        })
      );
      expect(frame.ready()).toBe(true);
      expect(posted).toEqual([
        {
          type: 'macro:frame:theme',
          theme: 'light',
          tokens: { '--color-ink': '#111' },
        },
        {
          type: 'macro:frame:theme',
          theme: 'light',
          tokens: { '--color-ink': '#222' },
        },
        {
          type: 'macro:frame:theme',
          theme: 'light',
          tokens: { '--color-ink': '#222' },
        },
      ]);
      dispose();
    });
  });

  it('ends the frame when a renewal is refused', async () => {
    const fetchView = vi
      .fn()
      .mockResolvedValueOnce(view('first', '2026-11-30T12:05:00Z'))
      .mockRejectedValueOnce(new Error('not found'));

    await createRoot(async (dispose) => {
      const frame = createArtifactFrame({
        documentId: () => DOCUMENT,
        version: () => undefined,
        scene: () => undefined,
        theme: () => 'light',
        fetchView,
      });
      await vi.waitFor(() => expect(frame.src()).toBeDefined());
      await vi.advanceTimersByTimeAsync(180_000);
      expect(frame.error()).toBeInstanceOf(Error);
      dispose();
    });
  });
});
