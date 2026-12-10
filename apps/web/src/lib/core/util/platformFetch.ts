import { convertFileSrc } from '@tauri-apps/api/core';
import { NATIVE_SESSION_SERVICE_URLS } from '../constant/servers';
import { isTauri } from './platform';
import { passResponse, prepareResponseObservers } from './response-observers';

const nativeServices = NATIVE_SESSION_SERVICE_URLS.map((url) => new URL(url));
// tauri-plugin-http's message when a URL is outside the capability's scope.
const SCOPE_DENIAL = 'url not allowed on the configured scope';
let originalFetch: typeof fetch | undefined;

/** True when the Tauri HTTP plugin refused a URL outside its capability scope. */
export function isNativeScopeDenialError(error: unknown): boolean {
  const message =
    typeof error === 'string'
      ? error
      : error instanceof Error
        ? error.message
        : undefined;
  return message?.startsWith(SCOPE_DENIAL) ?? false;
}

// Third-party hosts that allow any origin and require requests from the user's
// browser. The native HTTP client's scope doesn't list them and rejects them.
// Call background effects fetch MediaPipe's WASM from jsDelivr and its
// segmentation model from Google Cloud Storage (`@livekit/track-processors`).
const WEBVIEW_FETCH_HOSTS = new Set([
  'api.klipy.com',
  'cdn.jsdelivr.net',
  'storage.googleapis.com',
]);

/**
 * The largest request body handed to the Tauri HTTP plugin. Its JavaScript
 * sends a body over IPC as a JSON array with one number per byte, so the
 * renderer holds about 25 times the body and the native side parses all of
 * it: a 100 MB upload crashed the desktop app, and from about 134 MB the array
 * can't be built. Large desktop uploads go from Rust instead
 * (`uploadNativeStagedFileToPresignedUrl`). Anything else this large (native
 * builds too old for that, folder zips, files the app can't hand to Rust) gets
 * this error rather than a crash.
 */
export const NATIVE_HTTP_MAX_BODY_BYTES = 64 * 1024 * 1024;

/** A request body too large for the Tauri HTTP plugin; see above. */
export class NativeRequestTooLargeError extends Error {
  constructor(readonly bytes: number) {
    super(
      'This file is too large to upload from the app. Update Macro, or upload it from your browser.'
    );
    this.name = 'NativeRequestTooLargeError';
  }
}

/** A body's size in bytes, when it is known without reading it. */
function knownBodyBytes(body: BodyInit | null | undefined): number | undefined {
  if (body instanceof Blob) return body.size;
  if (body instanceof ArrayBuffer) return body.byteLength;
  if (ArrayBuffer.isView(body)) return body.byteLength;
  if (typeof body === 'string') return stringBodyBytes(body);
  return undefined;
}

/**
 * A string's UTF-8 size, as far as the limit needs it: each UTF-16 unit
 * encodes to one to three bytes, so only a string between a third of the
 * limit and the limit is encoded (one copy) to count.
 */
function stringBodyBytes(body: string): number {
  if (body.length > NATIVE_HTTP_MAX_BODY_BYTES) return body.length;
  if (body.length * 3 <= NATIVE_HTTP_MAX_BODY_BYTES) return body.length;
  return new TextEncoder().encode(body).byteLength;
}

/**
 * Called once by the entry point: routes Tauri's global fetch through
 * `createPlatformFetch`, the only place that chooses a transport.
 */
export function installPlatformFetch() {
  if (!isTauri()) return;

  const browserFetch = window.fetch;
  // The global override must call the transport, never `platformFetch`: that
  // reads the global back and would recurse until the stack overflows.
  const transport = initializePlatformFetch(browserFetch);
  window.fetch = new Proxy(browserFetch, {
    apply: (_target, thisArg, args: Parameters<typeof fetch>) =>
      transport.apply(thisArg, args),
  });
}

/** Exported for tests; production calls it through `installPlatformFetch`. */
export function initializePlatformFetch(
  webviewFetch: typeof fetch
): typeof fetch {
  originalFetch = webviewFetch;
  return createPlatformFetch(webviewFetch);
}

/** Explicit browser transport for APIs that require the webview's origin. */
export const webviewFetch: typeof fetch = (input, init) =>
  (originalFetch ?? globalThis.fetch)(input, init);

/** Native HTTP owns the desktop session cookie jar and bypasses remote CORS. */
export function createPlatformFetch(
  webviewFetch: typeof window.fetch
): typeof window.fetch {
  // Tauri sends invoke calls through global fetch. Preserve its webview-owned
  // endpoint or native HTTP recursively invokes itself and expands each payload.
  // Local files (`asset`) are also served only to the webview. Each protocol is
  // `<name>://localhost` or `http(s)://<name>.localhost`, depending on platform.
  const tauriProtocols = isTauri()
    ? ['ipc', 'asset'].map((protocol) => new URL(convertFileSrc('', protocol)))
    : [];
  return async (input, init) => {
    if (!isTauri()) return webviewFetch(input, init);
    const url = new URL(
      input instanceof Request ? input.url : String(input),
      document.baseURI
    );
    // Service URLs own authentication even when a development proxy happens to
    // share the page origin or use loopback. Webview and reqwest jars differ.
    const service = nativeServices.some(
      (base) =>
        url.origin === base.origin &&
        (url.pathname === base.pathname ||
          url.pathname.startsWith(`${base.pathname.replace(/\/$/, '')}/`))
    );
    // Assets share the webview origin; authenticated service prefixes take
    // precedence even when the development proxy shares that origin.
    if (
      tauriProtocols.some(
        (endpoint) =>
          url.protocol === endpoint.protocol && url.host === endpoint.host
      ) ||
      (!service && url.origin === new URL(document.baseURI).origin) ||
      url.protocol === 'data:' ||
      url.protocol === 'blob:' ||
      WEBVIEW_FETCH_HOSTS.has(url.hostname)
    ) {
      return webviewFetch(input, init);
    }
    const bytes = knownBodyBytes(init?.body);
    if (bytes !== undefined && bytes > NATIVE_HTTP_MAX_BODY_BYTES) {
      throw new NativeRequestTooLargeError(bytes);
    }
    const { fetch } = await import('@tauri-apps/plugin-http');
    // The plugin cancels only on `init.signal`, never on a `Request`'s own.
    const signal =
      init?.signal ?? (input instanceof Request ? input.signal : undefined);
    try {
      return await fetch(input, { ...init, signal });
    } catch (error) {
      // The plugin rejects with its Rust error text when no response arrives
      // (DNS, connect, TLS). Browser fetch rejects those with a TypeError, so
      // callers can treat both transports alike; the text stays as the message.
      // Cancellations and scope denials keep their text: they aren't outages.
      if (
        typeof error === 'string' &&
        !signal?.aborted &&
        !error.startsWith(SCOPE_DENIAL)
      )
        throw new TypeError(error);
      throw error;
    }
  };
}

// Native startup installs the transport explicitly; all callers share it.
export const platformFetch: typeof fetch = (input, init) => {
  try {
    const request = { ...init };
    // Fetch reads dictionary members through the prototype too. Snapshot their
    // values into writable fields so observers can annotate frozen/class inputs.
    if (init) {
      for (const key of [
        'body',
        'cache',
        'credentials',
        'headers',
        'integrity',
        'keepalive',
        'method',
        'mode',
        'priority',
        'redirect',
        'referrer',
        'referrerPolicy',
        'signal',
        'window',
      ] as const) {
        if (!Object.hasOwn(request, key) && key in init)
          Object.defineProperty(request, key, {
            value: init[key],
            configurable: true,
            enumerable: true,
            writable: true,
          });
      }
    }
    const observe = prepareResponseObservers(input, request);
    const response = globalThis.fetch(input, request);
    return observe === passResponse ? response : response.then(observe);
  } catch (error) {
    return Promise.reject(error);
  }
};
