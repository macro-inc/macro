import { afterEach, describe, expect, it, vi } from 'vitest';
import { openNangoConnectUI } from './connect-ui';

const NANGO_ORIGIN = 'https://connect.nango.dev';

afterEach(() => {
  document.body.innerHTML = '';
});

/** A message as Nango's hosted page posts it to this window. */
function fromNango(data: unknown, origin = NANGO_ORIGIN) {
  window.dispatchEvent(new MessageEvent('message', { origin, data }));
}

describe('Nango Connect UI', () => {
  it('reports a connection, a close and errors, and nothing else', async () => {
    const onEvent = vi.fn();
    await openNangoConnectUI({ token: 'nc_fixture', onEvent });
    fromNango({ type: 'ready' });
    fromNango({ type: 'settings_changed', payload: {} });
    fromNango({ type: 'something_new' });
    // Only Nango's own origin speaks for the UI.
    fromNango(
      { type: 'connect', payload: { connectionId: 'forged' } },
      'https://connect.example'
    );
    expect(onEvent).not.toHaveBeenCalled();
    fromNango({
      type: 'error',
      payload: { errorType: 'window_closed', errorMessage: 'closed' },
    });
    fromNango({
      type: 'connect',
      payload: { connectionId: 'conn_fixture', providerConfigKey: 'slack' },
    });
    fromNango({ type: 'close' });
    expect(onEvent.mock.calls).toEqual([
      [{ type: 'error' }],
      [{ type: 'success', connectionId: 'conn_fixture' }],
      [{ type: 'close' }],
    ]);
  });

  it('removes the iframe and stops listening when closed', async () => {
    const onEvent = vi.fn();
    const ui = await openNangoConnectUI({ token: 'nc_fixture', onEvent });
    expect(document.querySelector('iframe#connect-ui')).not.toBeNull();
    ui.close();
    expect(document.querySelector('iframe')).toBeNull();
    fromNango({ type: 'close' });
    expect(onEvent).not.toHaveBeenCalled();
  });

  it('mounts inside the given container and still sends the token', async () => {
    const container = document.createElement('div');
    document.body.appendChild(container);
    await openNangoConnectUI({
      token: 'nc_fixture',
      container,
      onEvent: vi.fn(),
    });
    const iframe = container.querySelector('iframe')!;
    expect(new URL(iframe.src).origin).toBe(NANGO_ORIGIN);
    expect(document.querySelectorAll('iframe')).toHaveLength(1);
    // The moved iframe reloads and announces itself; the token follows.
    const postMessage = vi.spyOn(iframe.contentWindow!, 'postMessage');
    fromNango({ type: 'ready' });
    expect(postMessage).toHaveBeenCalledWith(
      { type: 'session_token', sessionToken: 'nc_fixture' },
      '*'
    );
  });
});
