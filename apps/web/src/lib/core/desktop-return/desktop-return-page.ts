/** The browser page a desktop flow in the system browser returns to, on the web origin. */
export const DESKTOP_RETURN_PATH = '/app/desktop-return.html';

/** The query key that carries the app route to reopen. */
const TO_KEY = 'to';

/** The desktop app's own scheme, opened at its root. */
const DESKTOP_APP = 'macro:///';

/**
 * The URL of the return page that reopens the desktop app at `appPath`, a
 * router path with its query, such as `/settings/usage?aiCreditsSuccess=true`.
 */
export function desktopReturnPageUrl(appPath: string, webOrigin: string) {
  const url = new URL(DESKTOP_RETURN_PATH, webOrigin);
  url.searchParams.set(TO_KEY, appPath);
  return url.href;
}

/**
 * The deep link for an app route path. The query is anyone's to write, so
 * only a path inside the app is honoured; anything else opens the app as is.
 */
export function desktopDeepLink(appPath: string | null): string {
  if (!appPath?.startsWith('/') || appPath.includes('\\')) return DESKTOP_APP;
  const link = new URL(`${DESKTOP_APP}${appPath.slice(1)}`);
  const inApp =
    link.protocol === 'macro:' &&
    link.host === '' &&
    !link.pathname.startsWith('//');
  return inApp ? link.href : DESKTOP_APP;
}

/**
 * Standalone browser page that ends a desktop flow run in the system browser,
 * such as Stripe checkout or the billing portal; no Macro browser login is
 * needed. The desktop webview's own origin doesn't resolve in a browser and an
 * https link doesn't open the app, so the flow returns here and the page
 * hands the app route to `macro:///`.
 */
export function mountDesktopReturn(
  root: HTMLElement,
  returnToApp: (href: string) => void = (href) => window.location.assign(href)
) {
  const params = new URLSearchParams(window.location.search);
  history.replaceState(null, '', window.location.pathname);
  const href = desktopDeepLink(params.get(TO_KEY));
  root.textContent = 'Return to Macro to continue.';
  const link = document.createElement('a');
  link.href = href;
  link.textContent = 'Return to Macro';
  root.appendChild(link);
  // Hand back to the app without waiting for a click; the link stays as the
  // fallback when the browser blocks or the person dismisses the prompt.
  returnToApp(href);
}
