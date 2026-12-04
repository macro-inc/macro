import { describe, expect, it } from 'vitest';
import {
  FRAME_SANDBOX,
  frameOrigin,
  frameSrc,
  readFrameMessage,
  renewalDelayMs,
} from './frame-message';

const DOCUMENT = '0190f5a0-0000-7000-8000-000000000001';
const FRAME_URL = `https://frame.artifacts.example.com/${DOCUMENT}?v=2#https://${DOCUMENT}.artifacts.example.com/t/abc.def/index.html`;

describe('frame URL', () => {
  it('adds the theme without touching the page in the fragment', () => {
    const src = frameSrc(FRAME_URL, 'dark');
    const url = new URL(src);
    expect(url.searchParams.get('theme')).toBe('dark');
    expect(url.searchParams.get('v')).toBe('2');
    expect(url.hash).toBe(new URL(FRAME_URL).hash);
  });

  it('talks only to the frame origin', () => {
    expect(frameOrigin(FRAME_URL)).toBe('https://frame.artifacts.example.com');
  });

  it('never lets the page open popups, submit forms or navigate the app', () => {
    for (const forbidden of [
      'allow-popups',
      'allow-forms',
      'allow-top-navigation',
      'allow-modals',
      'allow-downloads',
    ]) {
      expect(FRAME_SANDBOX).not.toContain(forbidden);
    }
  });
});

describe('token renewal', () => {
  it('renews well before the token expires', () => {
    const now = Date.parse('2026-11-30T12:00:00Z');
    expect(renewalDelayMs('2026-11-30T12:05:00Z', now)).toBe(180_000);
  });

  it('waits a little even when the token is about to expire or unreadable', () => {
    const now = Date.parse('2026-11-30T12:00:00Z');
    expect(renewalDelayMs('2026-11-30T11:59:00Z', now)).toBe(5_000);
    expect(renewalDelayMs('not a date', now)).toBe(5_000);
  });
});

describe('frame messages', () => {
  const frameWindow = {};
  const frame = {
    window: frameWindow,
    origin: 'https://frame.artifacts.example.com',
  };

  it('reads the page being ready', () => {
    expect(
      readFrameMessage(
        {
          source: frameWindow,
          origin: frame.origin,
          data: {
            type: 'macro:frame:page',
            message: { type: 'macro:ready', runtime: '1' },
          },
        },
        frame
      )
    ).toEqual({ kind: 'ready', runtime: '1' });
  });

  it('passes on other page messages for the runtime to handle', () => {
    expect(
      readFrameMessage(
        {
          source: frameWindow,
          origin: frame.origin,
          data: { type: 'macro:frame:page', message: { type: 'later' } },
        },
        frame
      )
    ).toEqual({ kind: 'other', message: { type: 'later' }, gesture: false });
  });

  it('carries the frame document’s gesture stamp, never the page’s', () => {
    const read = (data: object) =>
      readFrameMessage(
        { source: frameWindow, origin: frame.origin, data },
        frame
      );
    expect(
      read({
        type: 'macro:frame:page',
        message: { type: 'macro:request', gesture: true },
        gesture: true,
      })
    ).toMatchObject({ kind: 'other', gesture: true });
    expect(
      read({
        type: 'macro:frame:page',
        message: { type: 'macro:request', gesture: true },
      })
    ).toMatchObject({ kind: 'other', gesture: false });
  });

  it('reads the page’s content height', () => {
    expect(
      readFrameMessage(
        {
          source: frameWindow,
          origin: frame.origin,
          data: {
            type: 'macro:frame:page',
            message: { type: 'macro:size', height: 480 },
          },
        },
        frame
      )
    ).toEqual({ kind: 'size', height: 480 });
  });

  it('ignores messages from another window, origin or shape', () => {
    const data = {
      type: 'macro:frame:page',
      message: { type: 'macro:ready', runtime: '1' },
    };
    expect(
      readFrameMessage({ source: {}, origin: frame.origin, data }, frame)
    ).toBeUndefined();
    expect(
      readFrameMessage(
        {
          source: frameWindow,
          origin: `https://${DOCUMENT}.artifacts.example.com`,
          data,
        },
        frame
      )
    ).toBeUndefined();
    expect(
      readFrameMessage(
        { source: frameWindow, origin: frame.origin, data: 'macro:ready' },
        frame
      )
    ).toBeUndefined();
    expect(
      readFrameMessage(
        { source: undefined, origin: frame.origin, data },
        { window: undefined, origin: frame.origin }
      )
    ).toBeUndefined();
  });
});
