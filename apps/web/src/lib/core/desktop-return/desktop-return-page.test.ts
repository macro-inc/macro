import { afterEach, describe, expect, it, vi } from 'vitest';
import { browserReturnUrl } from './browser-return-url';
import { desktopDeepLink, mountDesktopReturn } from './desktop-return-page';

const WEB_ORIGIN = 'https://macro.com';

afterEach(() => {
  document.body.innerHTML = '';
  history.replaceState(null, '', '/');
});

/** Open the return page at the URL a flow was sent to, as the browser does. */
function landOn(url: string) {
  const { pathname, search } = new URL(url);
  history.replaceState(null, '', `${pathname}${search}`);
  const root = document.createElement('main');
  document.body.appendChild(root);
  const returnToApp = vi.fn();
  mountDesktopReturn(root, returnToApp);
  return { root, returnToApp };
}

describe('browserReturnUrl', () => {
  it('returns web and mobile to the route under /app on the web origin', () => {
    expect(
      browserReturnUrl('/?subscriptionSuccess=true&type=max', false, WEB_ORIGIN)
    ).toBe(`${WEB_ORIGIN}/app/?subscriptionSuccess=true&type=max`);
    expect(browserReturnUrl('/settings/usage', false, WEB_ORIGIN)).toBe(
      `${WEB_ORIGIN}/app/settings/usage`
    );
  });

  it('returns the desktop app through a page on the web origin, never its webview origin', () => {
    const url = new URL(
      browserReturnUrl('/?subscriptionSuccess=true', true, WEB_ORIGIN)
    );
    expect(url.origin).toBe(WEB_ORIGIN);
    expect(url.pathname).toBe('/app/desktop-return.html');
  });
});

describe('desktop return page', () => {
  it.each([
    [
      '/?subscriptionSuccess=true&type=business',
      'macro:///?subscriptionSuccess=true&type=business',
    ],
    ['/?subscriptionCancel=true', 'macro:///?subscriptionCancel=true'],
    [
      '/onboarding?subscriptionSuccess=true&type=premium',
      'macro:///onboarding?subscriptionSuccess=true&type=premium',
    ],
    [
      '/settings/usage?aiCreditsSuccess=true',
      'macro:///settings/usage?aiCreditsSuccess=true',
    ],
    ['/', 'macro:///'],
  ])('hands %s back to the app with its query', (appPath, deepLink) => {
    const { root, returnToApp } = landOn(
      browserReturnUrl(appPath, true, WEB_ORIGIN)
    );

    // The link stays as the fallback when the browser blocks the hand-off.
    expect(root.querySelector('a')?.href).toBe(deepLink);
    expect(returnToApp).toHaveBeenCalledExactlyOnceWith(deepLink);
    expect(location.search).toBe('');
  });

  it.each([
    null,
    '',
    'settings',
    '//evil.example/path',
    '/\\evil.example',
    '/..//evil.example',
    'https://evil.example/',
    'javascript:alert(1)',
  ])('opens the app as it is for %j, which is no app route', (to) => {
    expect(desktopDeepLink(to)).toBe('macro:///');
  });
});
