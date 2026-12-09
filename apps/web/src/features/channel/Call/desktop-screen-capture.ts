/**
 * Screen capture in the macOS desktop app.
 *
 * Chromium runs there without a screen picker and refuses
 * `getDisplayMedia()`. The app lists sources natively, shows its own picker,
 * arms a one-shot native grant, and opens the chosen source with Chromium's
 * desktop `getUserMedia()` constraints.
 */

import { invoke } from '@app/lib/tauri/invoke';
import { isTauri } from '@core/util/platform';
import { errAsync, ResultAsync } from 'neverthrow';

export type ScreenCaptureSource = {
  /** Chromium's desktop media id, e.g. `screen:1:0` or `window:42:0`. */
  id: string;
  kind: 'screen' | 'window';
  /** The window title, when macOS exposes it. */
  name: string | null;
  appName: string | null;
  builtin: boolean;
};

export type ScreenCaptureSources = {
  /** Whether macOS Screen Recording access is granted. */
  hasAccess: boolean;
  sources: ScreenCaptureSource[];
};

export type ListScreenCaptureSourcesError =
  | { kind: 'unsupported' }
  | { kind: 'native'; error: unknown };

const LIST_COMMAND = 'list_screen_capture_sources';

/**
 * Lists the screens and windows the user can share. `unsupported` outside the
 * macOS app, and on native builds from before the picker shipped.
 */
export function listScreenCaptureSources(): ResultAsync<
  ScreenCaptureSources,
  ListScreenCaptureSourcesError
> {
  if (!isTauri()) return errAsync({ kind: 'unsupported' });
  return ResultAsync.fromPromise(
    invoke<ScreenCaptureSources>(LIST_COMMAND),
    (error): ListScreenCaptureSourcesError =>
      error === `Command ${LIST_COMMAND} not found`
        ? { kind: 'unsupported' }
        : { kind: 'native', error }
  );
}

/** Shows the macOS Screen Recording prompt the first time it is asked. */
export function requestScreenCaptureAccess(): Promise<boolean> {
  return invoke<boolean>('request_screen_capture_access');
}

/**
 * Chromium's desktop capture constraints, which the DOM types don't describe:
 * `mandatory` predates the standard constraint syntax.
 */
function desktopCaptureConstraints(
  sourceId: string,
  limits: { longSide: number; frameRate: number }
): MediaStreamConstraints {
  const constraints = {
    audio: false,
    video: {
      mandatory: {
        chromeMediaSource: 'desktop',
        chromeMediaSourceId: sourceId,
        maxFrameRate: limits.frameRate,
        maxWidth: limits.longSide,
        maxHeight: limits.longSide,
      },
    },
  };
  return constraints as unknown as MediaStreamConstraints;
}

// A Retina or 5K display captures at its native size, which costs the
// sharer's CPU to encode at 30 fps. Chromium scales the capture down within
// these bounds, keeping its aspect ratio; text at 2560 stays sharp. Capping
// the long side, not a landscape box, keeps portrait displays and tall
// windows at full height.
const SHARE_LIMITS = { longSide: 2560, frameRate: 30 };
const THUMBNAIL_LIMITS = { longSide: 480, frameRate: 5 };

async function openSource(
  sourceId: string,
  limits: { longSide: number; frameRate: number }
): Promise<MediaStreamTrack> {
  await invoke('allow_screen_capture');
  const stream = await navigator.mediaDevices.getUserMedia(
    desktopCaptureConstraints(sourceId, limits)
  );
  const [track] = stream.getVideoTracks();
  if (!track) throw new Error('Screen capture returned no video track');
  return track;
}

/** Opens a video track of the source the user picked. */
export function captureScreenSource(
  sourceId: string
): Promise<MediaStreamTrack> {
  return openSource(sourceId, SHARE_LIMITS);
}

/** A display that never sends a frame (asleep, mirrored) gets no still. */
const THUMBNAIL_FRAME_TIMEOUT_MS = 1500;

async function firstFrame(track: MediaStreamTrack): Promise<string> {
  const video = document.createElement('video');
  video.muted = true;
  video.playsInline = true;
  video.srcObject = new MediaStream([track]);
  const loaded = new Promise<void>((resolve, reject) => {
    video.addEventListener('loadeddata', () => resolve(), { once: true });
    window.setTimeout(
      () => reject(new Error('Screen still timed out')),
      THUMBNAIL_FRAME_TIMEOUT_MS
    );
  });
  await Promise.all([video.play(), loaded]);
  const canvas = document.createElement('canvas');
  canvas.width = video.videoWidth;
  canvas.height = video.videoHeight;
  canvas.getContext('2d')?.drawImage(video, 0, 0);
  video.srcObject = null;
  return canvas.toDataURL('image/jpeg', 0.7);
}

/**
 * A still of a screen, so the picker shows which display is which. Each
 * still is one capture the user started by opening the picker; it stays on
 * this device and the capture stops right after its first frame.
 */
export async function captureScreenThumbnail(
  sourceId: string
): Promise<string> {
  const track = await openSource(sourceId, THUMBNAIL_LIMITS);
  try {
    return await firstFrame(track);
  } finally {
    // Always, so a still never leaves a screen being captured.
    track.stop();
  }
}
