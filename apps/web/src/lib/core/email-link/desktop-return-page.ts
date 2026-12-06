/** The browser page a desktop inbox connect returns to, on the web origin. */
export const DESKTOP_INBOX_LINK_RETURN_PATH = '/app/inbox-link-return.html';

const DESKTOP_INBOX_LINK_CALLBACK = 'macro:///inbox-link-callback';

/** The query keys the auth service's callback sets on the return URL. */
const CALLBACK_KEYS = [
  'link_id',
  'token',
  'email_link_error',
  'email_link_notice',
  'provider',
];

const CONNECTED_TEXT =
  'Authorization finished. Return to Macro to finish connecting your inbox.';

const ERROR_TEXT: Record<string, string> = {
  cancelled: 'Connection canceled. Return to Macro to continue.',
  expired:
    'This sign-in expired before it finished. Return to Macro to connect again.',
  admin_consent_required:
    'Your organization requires an IT admin to approve Macro. Return to Macro to continue.',
  gmail_not_granted:
    'The email permissions were not granted, so the account was not connected. Return to Macro to try again.',
};

const FAILED_TEXT =
  'The account was not connected. Return to Macro to try again.';

/** Only the table's own codes; the query is anyone's to write. */
function errorText(error: string): string {
  return Object.hasOwn(ERROR_TEXT, error) ? ERROR_TEXT[error] : FAILED_TEXT;
}

/**
 * Standalone browser page for a desktop inbox connect; no Macro browser login
 * is needed. The provider's consent ends here instead of on a `macro://`
 * redirect, which would leave the provider's last page on screen: the page
 * says how the connect ended and hands the callback to the app.
 */
export function mountDesktopInboxLinkReturn(
  root: HTMLElement,
  returnToApp: (href: string) => void = (href) => window.location.assign(href)
) {
  const params = new URLSearchParams(window.location.search);
  history.replaceState(null, '', window.location.pathname);
  const error = params.get('email_link_error');
  if (!error && !params.get('link_id')) {
    root.textContent =
      'This connection link has expired. Start again in Macro.';
    return;
  }
  const callback = new URL(DESKTOP_INBOX_LINK_CALLBACK);
  for (const key of CALLBACK_KEYS) {
    const value = params.get(key);
    if (value !== null) callback.searchParams.set(key, value);
  }
  root.textContent = error ? errorText(error) : CONNECTED_TEXT;
  const link = document.createElement('a');
  link.href = callback.href;
  link.textContent = 'Return to Macro';
  root.appendChild(link);
  // Hand back to the app without waiting for a click; the link stays as the
  // fallback when the browser blocks or the person dismisses the prompt.
  returnToApp(callback.href);
}
