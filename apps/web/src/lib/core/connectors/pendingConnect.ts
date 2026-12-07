import type { ConnectAppSurface } from '@macro-inc/lexical-core';
import { createSignal } from 'solid-js';

/**
 * An app somebody asked to connect from outside the Connections page (an
 * agent reply's "Connect X" chip). The chip sets it and opens Settings →
 * Integrations, which consumes it and starts connecting the app. A signal rather than a URL parameter because the settings
 * layout rebuilds its URL from split state and drops query strings.
 */
export type PendingConnectRequest = {
  appSlug: string;
  intent?: 'import-slack-channels';
  /** `import`: connect what the app's importer reads. */
  surface?: ConnectAppSurface;
};

const [pendingConnectApp, setPendingConnectApp] =
  createSignal<PendingConnectRequest>();

/** Ask the Connections page to start connecting `appSlug` once it shows. */
export function requestConnectApp(
  appSlug: string,
  intent?: PendingConnectRequest['intent'],
  surface?: ConnectAppSurface
) {
  setPendingConnectApp({ appSlug, intent, surface });
}

/** The app slug waiting to be connected, if any. */
export { pendingConnectApp };

/** Mark the pending request as taken so it runs exactly once. */
export function clearPendingConnectApp() {
  setPendingConnectApp(undefined);
}
