import type RFB from '@novnc/novnc';

/**
 * View-only noVNC reads the guest's clipboard (ServerCutText) and drops it
 * unannounced. The harness sends it only to the driver: hand each one to
 * `onText`, while noVNC stays view only for everything else. Runs in the
 * sandboxed frame, which passes the text on to the transport.
 */
export function announceGuestClipboard(
  rfb: RFB,
  onText: (text: string) => void
) {
  const cutText = rfb._handleServerCutText;
  rfb._handleServerCutText = function () {
    const viewOnly = this._viewOnly;
    this._viewOnly = false;
    try {
      return cutText.call(this);
    } finally {
      this._viewOnly = viewOnly;
    }
  };
  rfb.addEventListener('clipboard', (event) => {
    const text = event instanceof CustomEvent ? event.detail?.text : undefined;
    if (typeof text === 'string') onText(text);
  });
}
