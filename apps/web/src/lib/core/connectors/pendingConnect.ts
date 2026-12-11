import { createSignal } from 'solid-js';
import { integrationId } from './integration-id';

/**
 * An app somebody asked to connect from outside the Connections page (an
 * agent reply's "Connect X" chip). The chip sets it and opens Settings →
 * Integrations, which consumes it and starts connecting the app. A signal rather than a URL parameter because the settings
 * layout rebuilds its URL from split state and drops query strings.
 */
export type PendingConnectRequest = {
  appSlug: string;
  /** What users know the app as (its catalog name), for messages. */
  name?: string;
  intent?: 'import-slack-channels';
};

const [pendingConnectApp, setPendingConnectApp] =
  createSignal<PendingConnectRequest>();

/** Ask the Connections page to start connecting `appSlug` once it shows. */
export function requestConnectApp(
  appSlug: string,
  options?: Pick<PendingConnectRequest, 'name' | 'intent'>
) {
  setPendingConnectApp({ appSlug: integrationId(appSlug), ...options });
}

/** The app slug waiting to be connected, if any. */
export { pendingConnectApp };

/** Mark the pending request as taken so it runs exactly once. */
export function clearPendingConnectApp() {
  setPendingConnectApp(undefined);
}
