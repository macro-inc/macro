/**
 * When the render host's picture of a page may be taken: once the page said
 * it is ready, no request it made has been in flight for a quiet spell, and
 * the host's fonts are ready. A page that is ready but keeps asking for
 * data is taken at the cap; one that never got ready, or that the frame
 * refused, is not taken at all.
 */

import { fireAndForget } from '@core/util/fireAndForget';

export type RenderOutcome =
  | { ok: true }
  | { ok: false; reason: 'not_ready' | 'refused' };

/** How long no request may be in flight before the page counts as settled. */
export const RENDER_QUIET_MS = 800;

/** The longest a render waits, from the start. */
export const RENDER_CAP_MS = 12_000;

export type RenderSettle = {
  /** The page said it is ready. */
  ready(): void;
  /** A request of the page's went out. */
  requestStarted(): void;
  /** A request of the page's was answered (or failed). */
  requestEnded(): void;
  /** The frame could not be shown. */
  refused(): void;
  /** The outcome, once; later calls change nothing. */
  outcome: Promise<RenderOutcome>;
};

export function createRenderSettle(
  options: {
    quietMs?: number;
    capMs?: number;
    /** What must also be done before the page counts as settled. */
    fontsReady?: Promise<unknown>;
  } = {}
): RenderSettle {
  const quietMs = options.quietMs ?? RENDER_QUIET_MS;
  const capMs = options.capMs ?? RENDER_CAP_MS;
  let isReady = false;
  let inFlight = 0;
  let fontsDone = options.fontsReady === undefined;
  let quiet = false;
  let settled = false;
  let quietTimer: ReturnType<typeof setTimeout> | undefined;
  let resolve: (outcome: RenderOutcome) => void = () => {};
  const outcome = new Promise<RenderOutcome>((done) => {
    resolve = done;
  });

  const settle = (result: RenderOutcome) => {
    if (settled) return;
    settled = true;
    clearTimeout(quietTimer);
    clearTimeout(capTimer);
    resolve(result);
  };

  const settleIfDone = () => {
    if (quiet && fontsDone) settle({ ok: true });
  };

  const armQuiet = () => {
    clearTimeout(quietTimer);
    quiet = false;
    if (settled || !isReady || inFlight > 0) return;
    quietTimer = setTimeout(() => {
      quiet = true;
      settleIfDone();
    }, quietMs);
  };

  const capTimer = setTimeout(() => {
    settle(isReady ? { ok: true } : { ok: false, reason: 'not_ready' });
  }, capMs);

  // Fonts that fail to load are as done as they will get.
  const waitForFonts = async (fonts: Promise<unknown>) => {
    try {
      await fonts;
    } catch {
      // Nothing more to wait for.
    }
    fontsDone = true;
    settleIfDone();
  };
  if (options.fontsReady) {
    fireAndForget(waitForFonts(options.fontsReady), 'artifact-render-fonts');
  }

  return {
    ready() {
      if (isReady) return;
      isReady = true;
      armQuiet();
    },
    requestStarted() {
      inFlight += 1;
      armQuiet();
    },
    requestEnded() {
      inFlight = Math.max(0, inFlight - 1);
      armQuiet();
    },
    refused() {
      settle({ ok: false, reason: 'refused' });
    },
    outcome,
  };
}
