import { describe, expect, it } from 'vitest';
import {
  gateGetUserMedia,
  type MediaAccess,
  type MediaDevice,
  requestedDevices,
} from './macos-media-access';

function fakeMediaDevices() {
  const opened: MediaStreamConstraints[] = [];
  const stream = {} as MediaStream;
  const mediaDevices = {
    getUserMedia: async (constraints?: MediaStreamConstraints) => {
      opened.push(constraints ?? {});
      return stream;
    },
  } as MediaDevices;
  return { mediaDevices, opened, stream };
}

function answering(answers: Partial<Record<MediaDevice, MediaAccess>>) {
  const asked: MediaDevice[] = [];
  const requestAccess = async (device: MediaDevice) => {
    asked.push(device);
    return answers[device] ?? 'granted';
  };
  return { asked, requestAccess };
}

describe('requestedDevices', () => {
  it('asks for the microphone before the camera', () => {
    expect(requestedDevices({ audio: true, video: { width: 1280 } })).toEqual([
      'microphone',
      'camera',
    ]);
  });

  it('leaves screen capture to its own macOS permission', () => {
    // Chromium's pre-standard `mandatory` form, which the DOM types omit.
    const video: MediaTrackConstraints = {};
    Object.assign(video, { mandatory: { chromeMediaSource: 'desktop' } });
    expect(requestedDevices({ audio: false, video })).toEqual([]);
  });
});

describe('gateGetUserMedia', () => {
  it('opens devices macOS allows', async () => {
    const { mediaDevices, opened, stream } = fakeMediaDevices();
    const { asked, requestAccess } = answering({});
    gateGetUserMedia(mediaDevices, requestAccess);

    await expect(
      mediaDevices.getUserMedia({ audio: true, video: true })
    ).resolves.toBe(stream);
    expect(asked).toEqual(['microphone', 'camera']);
    expect(opened).toHaveLength(1);
  });

  it('refuses a device macOS refused, as Chrome does, without opening it', async () => {
    const { mediaDevices, opened } = fakeMediaDevices();
    gateGetUserMedia(
      mediaDevices,
      answering({ camera: 'denied' }).requestAccess
    );

    await expect(
      mediaDevices.getUserMedia({ video: true })
    ).rejects.toMatchObject({ name: 'NotAllowedError' });
    expect(opened).toHaveLength(0);
  });

  it('lets capture proceed when macOS cannot be asked', async () => {
    const { mediaDevices, opened } = fakeMediaDevices();
    gateGetUserMedia(
      mediaDevices,
      answering({ microphone: 'unknown' }).requestAccess
    );

    await mediaDevices.getUserMedia({ audio: true });
    expect(opened).toEqual([{ audio: true }]);
  });
});
