import { invoke } from '@app/lib/tauri/invoke';
import {
  isAllowedLinkUrl,
  LINK_PROTOCOLS,
} from '@macro-inc/lexical-core/utils/link-url';
import shortuuid from 'short-uuid';
import { fireAndForget } from './fireAndForget';
import { getNativeMobilePlatform, isTauri } from './platform';
import { getWebOrigin } from './webOrigin';

const short = shortuuid(shortuuid.constants.flickrBase58, {
  consistentLength: false,
});

function unwrapShortId(id: string): string {
  // Check if a string is valid (length and alphabet) *AND* translates to a valid UUID
  if (short.validate(id, true)) {
    return short.toUUID(id);
  }
  return id;
}

/** Handles a URL before the default in-app / new-tab behavior. Returns true
 * when it took ownership of the URL (so no further handling runs). */
type ExternalUrlInterceptor = (url: string) => boolean;

// Insertion-ordered; a Set dedupes a handler registered more than once (e.g.
// if the registering component remounts).
const externalUrlInterceptors = new Set<ExternalUrlInterceptor>();

/**
 * The schemes {@link openExternalUrl} opens: a link's, plus the macOS settings
 * pane `CallMediaPermissionHelp` opens for camera and microphone access.
 * Relative URLs open too.
 */
const OPENABLE_PROTOCOLS: ReadonlySet<string> = new Set([
  ...LINK_PROTOCOLS,
  'x-apple.systempreferences:',
]);

const HTTP_PROTOCOLS: ReadonlySet<string> = new Set(['http:', 'https:']);

/** Validate saved external destinations without accepting relative or local URLs. */
export function getAllowedHttpUrl(url?: string | null): string | undefined {
  if (!url || !isAllowedLinkUrl(url, HTTP_PROTOCOLS) || !isAbsoluteUrl(url))
    return;
  return url;
}

/**
 * Registers a handler consulted by {@link openExternalUrl} before its default handling.
 * Interceptors are tried in registration order and the first to return true takes ownership of the URL.
 *
 * Returns a function that unregisters the interceptor.
 */
export function registerExternalUrlInterceptor(
  interceptor: ExternalUrlInterceptor
): () => void {
  externalUrlInterceptors.add(interceptor);
  return () => {
    externalUrlInterceptors.delete(interceptor);
  };
}

/**
 * The single entry point for opening a URL from user content or UI actions —
 * use this instead of `window.open`. Registered interceptors are tried first,
 * in registration order, and the first to claim the URL wins; anything left
 * over opens a new tab on web / the system browser.
 */
export function openExternalUrl(
  url: string,
  options: { skipInterceptors?: boolean } = {}
) {
  // Callers pass URLs from content and other users; a script or local scheme
  // must never reach a window or the native shell.
  if (!isAllowedLinkUrl(url, OPENABLE_PROTOCOLS)) {
    console.warn('openExternalUrl: refused a URL with an unsupported scheme');
    return;
  }

  if (!options.skipInterceptors) {
    for (const interceptor of externalUrlInterceptors) {
      if (interceptor(url)) return;
    }
  }

  if (getNativeMobilePlatform()) {
    // Mobile webviews have no new-window hook, so a same-window navigation
    // reaches the native navigation plugin, which cancels it and opens the URL
    // in the system browser.
    window.open(url, '_self')?.focus();
    return;
  }

  // The native command takes only absolute URLs; anything else (a typed
  // `example.com`) opens as a popup while the click's gesture is still live.
  if (isTauri() && isAbsoluteUrl(url)) {
    fireAndForget(openFromDesktop(url), 'open-external-url');
    return;
  }

  window.open(url, '_blank', 'noopener,noreferrer')?.focus();
}

// `URL.canParse` is missing from older WebKitGTK releases.
function isAbsoluteUrl(url: string): boolean {
  try {
    new URL(url);
    return true;
  } catch {
    return false;
  }
}

/**
 * Desktop hands the URL to the native navigation policy, which opens the system
 * browser or routes an app link in-app. Never navigate the app's own page: that
 * runs its beforeunload handlers (which can raise a leave-page prompt that
 * blocks the window) before the native side cancels the navigation. A
 * popup request is no substitute: WebKitGTK drops one once the click's user
 * gesture has expired, as it has after an awaited OAuth start.
 */
async function openFromDesktop(url: string) {
  let opened: boolean;
  try {
    opened = await invoke<boolean>('open_external_url', { url });
  } catch (error) {
    // A native shell older than the command, or a failed call. The popup reaches the
    // new-window hook on macOS and Windows; WebKitGTK may drop it now that
    // the click's gesture has expired, as it did before the command existed.
    window.open(url, '_blank', 'noopener,noreferrer');
    if (error === 'Command open_external_url not found') return;
    throw error;
  }
  // A standalone document on the app's origin needs a popup webview (no
  // caller opens one through here today; WebKitGTK may drop it, as above).
  if (!opened) window.open(url, '_blank', 'noopener,noreferrer');
}

export function transformShortIdInUrlPathname(pathname: string) {
  const parts = pathname.split('/');
  const newParts = [];
  for (const part of parts) {
    newParts.push(unwrapShortId(part));
  }
  const newPathname = newParts.join('/');
  return newPathname;
}

/** Canonical route segments that differ from the entity type. Email threads
 * open in Mail; /app/email is the legacy block URL. */
const ROUTE_SEGMENTS = new Map([
  ['routine', 'routines'],
  ['email', 'mail'],
]);

export function buildSimpleEntityUrl(
  entity: { type: string; id: string },
  params?: Record<string, string>
): string {
  const type = ROUTE_SEGMENTS.get(entity.type) ?? entity.type;
  const urlString = `${getWebOrigin()}/app/${type}/${entity.id}`;
  const url = new URL(urlString);
  if (params) {
    for (const [key, value] of Object.entries(params)) {
      url.searchParams.set(key, value);
    }
  }
  return url.toString();
}
