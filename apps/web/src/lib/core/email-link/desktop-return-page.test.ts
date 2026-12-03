import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountDesktopInboxLinkReturn } from './desktop-return-page';

const LINK_ID = '0f9c1b9e-2a4d-4c55-9a77-1b2d3c4e5f60';

afterEach(() => {
  document.body.innerHTML = '';
  history.replaceState(null, '', '/');
});

function mountAt(search: string) {
  history.replaceState(null, '', `/app/inbox-link-return.html${search}`);
  const root = document.createElement('main');
  document.body.appendChild(root);
  const returnToApp = vi.fn();
  mountDesktopInboxLinkReturn(root, returnToApp);
  return { root, returnToApp };
}

describe('desktop inbox connect return page', () => {
  it('hands a finished consent to the app and keeps a link to it', () => {
    const { root, returnToApp } = mountAt(
      `?link_id=${LINK_ID}&token=${LINK_ID}`
    );

    expect(root.textContent).toContain(
      'Authorization finished. Return to Macro to finish connecting your inbox.'
    );
    const link = root.querySelector('a')!;
    expect(link.textContent).toBe('Return to Macro');
    const callback = new URL(link.href);
    expect(callback.protocol).toBe('macro:');
    expect(callback.pathname).toBe('/inbox-link-callback');
    expect(callback.searchParams.get('link_id')).toBe(LINK_ID);
    expect(callback.searchParams.get('token')).toBe(LINK_ID);
    expect(returnToApp).toHaveBeenCalledExactlyOnceWith(link.href);
    expect(location.search).toBe('');
  });

  it.each([
    ['cancelled', 'Connection canceled. Return to Macro to continue.'],
    [
      'expired',
      'This sign-in expired before it finished. Return to Macro to connect again.',
    ],
    [
      'admin_consent_required',
      'Your organization requires an IT admin to approve Macro. Return to Macro to continue.',
    ],
    [
      'gmail_not_granted',
      'The email permissions were not granted, so the account was not connected. Return to Macro to try again.',
    ],
    ['failed', 'The account was not connected. Return to Macro to try again.'],
  ])('says how a %s connect ended and passes it on', (error, message) => {
    const { root, returnToApp } = mountAt(
      `?link_id=${LINK_ID}&email_link_error=${error}&provider=outlook`
    );

    expect(root.textContent).toContain(message);
    const callback = new URL(root.querySelector('a')!.href);
    expect(callback.pathname).toBe('/inbox-link-callback');
    expect(callback.searchParams.get('email_link_error')).toBe(error);
    expect(callback.searchParams.get('provider')).toBe('outlook');
    expect(callback.searchParams.get('link_id')).toBe(LINK_ID);
    expect(returnToApp).toHaveBeenCalledExactlyOnceWith(callback.href);
  });

  it.each(['toString', 'constructor', '__proto__'])(
    'treats an unknown %s outcome as not connected',
    (error) => {
      const { root } = mountAt(`?link_id=${LINK_ID}&email_link_error=${error}`);

      expect(root.textContent).toContain(
        'The account was not connected. Return to Macro to try again.'
      );
    }
  );

  it('passes on only the callback keys', () => {
    const { root } = mountAt(
      `?link_id=${LINK_ID}&token=${LINK_ID}&next=https%3A%2F%2Fexample.com`
    );

    const callback = new URL(root.querySelector('a')!.href);
    expect([...callback.searchParams.keys()]).toEqual(['link_id', 'token']);
  });

  it('opens nothing without a connect outcome', () => {
    const { root, returnToApp } = mountAt('');

    expect(root.textContent).toBe(
      'This connection link has expired. Start again in Macro.'
    );
    expect(root.querySelector('a')).toBeNull();
    expect(returnToApp).not.toHaveBeenCalled();
  });
});
