/**
 * Camera and microphone access in the macOS app.
 *
 * Chrome asks macOS for capture access before opening a device and turns a
 * refusal into `NotAllowedError`; the app's Chromium (CEF Alloy) has no such
 * step, so a refusal surfaces as a device error instead, if at all. Every
 * `getUserMedia()` here (call setup, LiveKit, dictation) asks the app first,
 * which shows the macOS prompt once and refuses as Chrome would.
 */
import { isMacDesktopPlatform } from '@core/util/platform';
import { Telemetry } from '@macro-inc/observability';
import { invoke } from '@tauri-apps/api/core';
import { ResultAsync } from 'neverthrow';
import { z } from 'zod';

export type MediaDevice = 'camera' | 'microphone';
const MEDIA_ACCESS = z.enum(['granted', 'denied', 'restricted', 'unknown']);
export type MediaAccess = z.infer<typeof MEDIA_ACCESS>;
export type RequestMediaAccess = (device: MediaDevice) => Promise<MediaAccess>;

const COMMAND = 'request_macos_media_access';

/** Whether a constraint asks for a device rather than a screen or window. */
function requestsDevice(constraint: boolean | MediaTrackConstraints = false) {
  if (constraint === false) return false;
  if (constraint === true) return true;
  // Screen capture names its source the pre-standard way (see
  // `desktop-screen-capture.ts`); macOS gates it separately.
  const legacy = constraint as { mandatory?: { chromeMediaSource?: unknown } };
  return legacy.mandatory?.chromeMediaSource === undefined;
}

/** The devices a request opens, microphone first, as call setup asks. */
export function requestedDevices(
  constraints: MediaStreamConstraints = {}
): MediaDevice[] {
  const devices: MediaDevice[] = [];
  if (requestsDevice(constraints.audio)) devices.push('microphone');
  if (requestsDevice(constraints.video)) devices.push('camera');
  return devices;
}

/** Asks macOS about `device`; a native build without the command can't say. */
export async function requestMacosMediaAccess(
  device: MediaDevice
): Promise<MediaAccess> {
  return Telemetry.span('call.media.system_access', async (span) => {
    span.setAttr('call.media.device', device);
    const result = await ResultAsync.fromPromise(
      invoke<unknown>(COMMAND, { device }),
      (error) => error
    );
    if (result.isErr()) {
      // Native builds from before this command shipped capture as before.
      if (result.error !== `Command ${COMMAND} not found`)
        console.error('[media] macOS access request failed', result.error);
      span.setAttr('call.media.system_access.outcome', 'failed');
      return 'unknown';
    }
    const access = MEDIA_ACCESS.safeParse(result.value).data ?? 'unknown';
    span.setAttr('call.media.system_access.outcome', access);
    return access;
  });
}

/** Makes `getUserMedia` ask macOS for each device before opening it. */
export function gateGetUserMedia(
  mediaDevices: MediaDevices,
  requestAccess: RequestMediaAccess
) {
  const getUserMedia = mediaDevices.getUserMedia.bind(mediaDevices);
  mediaDevices.getUserMedia = async (constraints) => {
    // The caller's trace is gone after the first await.
    const parent = Telemetry.captureContext();
    for (const device of requestedDevices(constraints)) {
      const access = await parent.run(() => requestAccess(device));
      if (access === 'denied' || access === 'restricted')
        throw new DOMException(
          `macOS privacy settings don't allow Macro to use the ${device}`,
          'NotAllowedError'
        );
    }
    return getUserMedia(constraints);
  };
}

let installed = false;

export function installMacosMediaAccess() {
  if (installed || !isMacDesktopPlatform() || !navigator.mediaDevices) return;
  installed = true;
  gateGetUserMedia(navigator.mediaDevices, requestMacosMediaAccess);
}
