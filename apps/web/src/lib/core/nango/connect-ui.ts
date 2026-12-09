/**
 * Nango's hosted Connect UI, through Nango's own browser SDK.
 *
 * Web only: the native apps open the connect session's link in the system
 * browser and poll the server instead, since their webviews load no
 * third-party pages.
 */
import type { ConnectUIEvent } from '@nangohq/frontend';
import { match } from 'ts-pattern';

export type NangoConnectEvent =
  /** Nango made the connection; the server still has to see it. */
  | { type: 'success'; connectionId: string }
  /** Something failed inside the flow; Nango shows it and lets the user retry. */
  | { type: 'error' }
  /** The user closed the Connect UI. */
  | { type: 'close' };

export type NangoConnectUI = {
  /** Remove the iframe and stop listening for events. */
  close: () => void;
};

/**
 * Open Nango's Connect UI with a connect-session token the server minted. The
 * session allows one integration, so the UI goes straight to its sign-in.
 */
export async function openNangoConnectUI(options: {
  /** Short-lived connect-session token minted by our backend for this user. */
  token: string;
  onEvent: (event: NangoConnectEvent) => void;
  /**
   * Where the iframe mounts; `document.body` by default. A modal dialog
   * disables pointer events on the body and traps focus inside its content,
   * so a surface opening this from inside one passes the dialog's content
   * element to keep the iframe clickable and typeable.
   */
  container?: HTMLElement;
}): Promise<NangoConnectUI> {
  // Loaded on first use, so the app's startup bundle never carries it.
  const { default: Nango } = await import('@nangohq/frontend');
  const ui = new Nango({ connectSessionToken: options.token }).openConnectUI({
    detectClosedAuthWindow: true,
    onEvent: (event: ConnectUIEvent) => {
      const mapped = match(event)
        .returnType<NangoConnectEvent | undefined>()
        .with({ type: 'connect' }, ({ payload }) => ({
          type: 'success' as const,
          connectionId: payload.connectionId,
        }))
        .with({ type: 'close' }, () => ({ type: 'close' as const }))
        .with({ type: 'error' }, () => ({ type: 'error' as const }))
        .with({ type: 'ready' }, { type: 'settings_changed' }, () => undefined)
        // Events a newer Connect UI adds are not ours to act on.
        .exhaustive(() => undefined);
      if (mapped) options.onEvent(mapped);
    },
  });
  // The SDK always appends its iframe to the body. Moving it reloads the
  // page inside, which announces itself again with 'ready', and the SDK
  // answers every 'ready' with the session token.
  if (options.container && ui.iframe) options.container.appendChild(ui.iframe);
  return { close: () => ui.close() };
}
