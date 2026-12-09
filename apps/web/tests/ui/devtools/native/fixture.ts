import type { DevtoolsEvent } from '../../../../src/lib/devtools';
import type { InvokeEventData } from '../../../../src/lib/devtools/tauri-ipc-tap';
import type { DevtoolsFixture } from '../fake-client';

const SOURCE = 'native';

/** One IPC call as the tap reports it. A failed call is an error. */
export function invokeEvent(seq: number, data: InvokeEventData): DevtoolsEvent {
  return {
    seq,
    at: 1_700_000_000_000 + seq,
    source: SOURCE,
    level: data.ok ? 'info' : 'error',
    name: 'invoke',
    data,
  };
}

/** The state of an iPhone. The snapshot adds the viewport of this page. */
const STATE = {
  platform: 'ios',
  os: 'ios',
  nativeBuild: 412,
  webVersion: '1.2.3',
  bundleBuild: 1_796_000_000_000,
  bundleUpdate: 'Idle',
  sizeClass: 'compact',
  mobileWidth: true,
  touchDevice: true,
  safeArea: { top: 47, right: 0, bottom: 34, left: 0 },
  online: true,
  notificationPermission: 'granted',
};

/** The native source of an iPhone, with two calls made. */
export default {
  id: SOURCE,
  title: 'Native',
  // A getter, so each read answers the viewport as it is then.
  get snapshot() {
    return {
      ...STATE,
      viewport: { width: window.innerWidth, height: window.innerHeight },
    };
  },
  events: [
    invokeEvent(1, {
      cmd: 'get_bundle_update_status',
      ms: 0.8,
      ok: true,
      error: null,
      argKeys: [],
      argBytes: 2,
    }),
    invokeEvent(2, {
      cmd: 'plugin:notifications|configure_recipient',
      ms: 2.5,
      ok: true,
      error: null,
      argKeys: ['payload'],
      argBytes: 42,
    }),
  ],
} satisfies DevtoolsFixture;
