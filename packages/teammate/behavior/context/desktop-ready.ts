/**
 * Waits for the agent's desktop: its browser's DevTools, its X display and
 * its sound server. A computer restored for a new agent starts them only once
 * the agent's boot is healthy (or 30 s after its start), and wakes can come
 * before that, so a first connection may find them still starting. Each wait
 * is bounded: past it the caller connects as before and fails with its own
 * error.
 */
import { stat } from 'node:fs/promises';

/** Longer than the image's fallback (30 s) plus a Chromium start. */
export const desktopWithinMs = 45_000;
const askEveryMs = 250;
/** How long one DevTools probe may take. */
const probeMs = 2_000;

export type Waiting = {
  readonly within?: number;
  readonly every?: number;
  readonly now?: () => number;
  readonly sleep?: (ms: number) => Promise<void>;
};

/** Asks `ready` until it answers true or `within` passes; whether it did. */
export const waitUntil = async (
  ready: () => Promise<boolean>,
  {
    within = desktopWithinMs,
    every = askEveryMs,
    now = () => performance.now(),
    sleep = (ms) => Bun.sleep(ms),
  }: Waiting = {}
): Promise<boolean> => {
  const deadline = now() + within;
  for (;;) {
    if (await ready().catch(() => false)) return true;
    const left = deadline - now();
    if (left <= 0) return false;
    await sleep(Math.min(every, left));
  }
};

/** Whether the browser at an `http(s)` DevTools endpoint answers; any other endpoint isn't waited for. */
export const devToolsAnswer =
  (endpoint: string, fetcher: typeof fetch = fetch) =>
  async (): Promise<boolean> => {
    const url = new URL(endpoint);
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return true;
    const response = await fetcher(new URL('/json/version', url), {
      signal: AbortSignal.timeout(probeMs),
    });
    return response.ok;
  };

/** The socket of a local X display (`:1` → `/tmp/.X11-unix/X1`); undefined for a remote or unset one. */
export const displaySocket = (
  display: string | undefined
): string | undefined => {
  const local = /^(?:unix)?:(\d+)(?:\.\d+)?$/.exec(display ?? '');
  return local === null ? undefined : `/tmp/.X11-unix/X${local[1]}`;
};

/** The socket of a `unix:` PulseAudio server; undefined for any other. */
export const soundSocket = (server: string | undefined): string | undefined =>
  server?.startsWith('unix:') ? server.slice('unix:'.length) : undefined;

const socketAt = (path: string | undefined) => async (): Promise<boolean> =>
  path === undefined || (await stat(path)).isSocket();

/** Waits for the agent's browser to answer on `endpoint`. */
export const waitForBrowser = (
  endpoint: string,
  waiting?: Waiting
): Promise<boolean> => waitUntil(devToolsAnswer(endpoint), waiting);

/** Waits for the X display `display` (DISPLAY) to have its socket. */
export const waitForDisplay = (
  display: string | undefined,
  waiting?: Waiting
): Promise<boolean> => waitUntil(socketAt(displaySocket(display)), waiting);

/** Waits for the sound server `server` (PULSE_SERVER) to have its socket. */
export const waitForSound = (
  server: string | undefined,
  waiting?: Waiting
): Promise<boolean> => waitUntil(socketAt(soundSocket(server)), waiting);
