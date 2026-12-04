/**
 * The app's side of the artifact frame protocol (see
 * `docs/architecture/artifacts.md`, "The runtime"). The app embeds Macro's
 * frame document, which embeds the page; every message passes through the
 * frame document, and the app accepts only messages from that iframe's
 * window and origin.
 */

export type FrameTheme = 'light' | 'dark';

/**
 * The viewer's resolved theme tokens (`--color-*`, `--font-*`; see
 * `FRAME_THEME_TOKENS`), which the runtime sets on the page for Macro's
 * stylesheet and the page's own styles.
 */
export type FrameThemeTokens = Readonly<Record<string, string>>;

/**
 * The frame document's sandbox: scripts on its own origin, and nothing else.
 * No popups, forms, modals, downloads or navigation of the app.
 */
export const FRAME_SANDBOX = 'allow-scripts allow-same-origin';

/** Ask for a new content token after this share of its remaining life. */
const RENEW_AFTER_SHARE = 0.6;

/** Never renew more often than this, whatever the server's clock says. */
const MIN_RENEW_DELAY_MS = 5_000;

/** The frame document's origin, the only one the app talks to. */
export function frameOrigin(frameUrl: string): string {
  return new URL(frameUrl).origin;
}

/**
 * The frame URL with the app's theme, so the page starts in it. The page URL
 * stays in the fragment, which no server sees.
 */
export function frameSrc(frameUrl: string, theme: FrameTheme): string {
  const url = new URL(frameUrl);
  url.searchParams.set('theme', theme);
  return url.toString();
}

/** How long to wait before renewing a token that expires at `expiresAt`. */
export function renewalDelayMs(expiresAt: string, now: number): number {
  const remaining = Date.parse(expiresAt) - now;
  if (!Number.isFinite(remaining)) return MIN_RENEW_DELAY_MS;
  return Math.max(
    MIN_RENEW_DELAY_MS,
    Math.floor(remaining * RENEW_AFTER_SHARE)
  );
}

/** A renewed content token, for the frame to pass to the page. */
export function tokenMessage(token: string) {
  return { type: 'macro:frame:token', token } as const;
}

/** The app's theme and its tokens, for the frame to pass to the page. */
export function themeMessage(theme: FrameTheme, tokens: FrameThemeTokens) {
  return { type: 'macro:frame:theme', theme, tokens } as const;
}

/**
 * Pass focus on to the page, once the app has focused the frame document, so
 * the page takes the person's keys.
 */
export function focusMessage() {
  return { type: 'macro:frame:focus' } as const;
}

/**
 * A message for the page (runtime 2: answers, the viewer and props), which
 * the frame passes on unchanged.
 */
export function relayMessage(message: object) {
  return { type: 'macro:frame:relay', message } as const;
}

/** What the page said, relayed by the frame. */
export type PageMessage =
  | { kind: 'ready'; runtime: string }
  | { kind: 'size'; height: number }
  | {
      kind: 'other';
      message: unknown;
      /**
       * Whether the person had just clicked or typed in the page, as the
       * frame document saw it; the page cannot set this.
       */
      gesture: boolean;
    };

/** The parts of a `MessageEvent` the app checks. */
export type IncomingMessage = {
  source: unknown;
  origin: string;
  data: unknown;
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

/**
 * The page message in `event` when it came from the frame document's window
 * at its origin; anything else is ignored.
 */
export function readFrameMessage(
  event: IncomingMessage,
  frame: { window: unknown; origin: string }
): PageMessage | undefined {
  if (frame.window === null || frame.window === undefined) return undefined;
  if (event.source !== frame.window || event.origin !== frame.origin) {
    return undefined;
  }
  const data = event.data;
  if (!isRecord(data) || data.type !== 'macro:frame:page') return undefined;

  const message = data.message;
  if (
    isRecord(message) &&
    message.type === 'macro:ready' &&
    typeof message.runtime === 'string'
  ) {
    return { kind: 'ready', runtime: message.runtime };
  }
  if (
    isRecord(message) &&
    message.type === 'macro:size' &&
    typeof message.height === 'number' &&
    Number.isFinite(message.height)
  ) {
    return { kind: 'size', height: message.height };
  }
  return { kind: 'other', message, gesture: data.gesture === true };
}
