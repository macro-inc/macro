import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => true) }));

const { captureScreenSource } = await import('../desktop-screen-capture');

afterEach(() => vi.unstubAllGlobals());

describe('captureScreenSource', () => {
  it('caps the long side of the capture at 1920 pixels and 30 fps', async () => {
    const track = { kind: 'video' } as MediaStreamTrack;
    const getUserMedia = vi.fn(async () => ({ getVideoTracks: () => [track] }));
    vi.stubGlobal('navigator', { mediaDevices: { getUserMedia } });

    await expect(captureScreenSource('screen:1:0')).resolves.toBe(track);
    expect(getUserMedia).toHaveBeenCalledWith({
      audio: false,
      video: {
        mandatory: {
          chromeMediaSource: 'desktop',
          chromeMediaSourceId: 'screen:1:0',
          maxWidth: 1920,
          maxHeight: 1920,
          maxFrameRate: 30,
        },
      },
    });
  });
});
