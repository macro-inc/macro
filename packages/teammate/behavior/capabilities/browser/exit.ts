/**
 * Which network the agent's browser runs on now, for spans: `residential`
 * (through a leased proxy) or `direct` (the computer's own address). Read
 * from the image's snapshot of what the browser started with
 * (`MUPPET_BROWSER_NETWORK_FILE`, `nix/macro-box`'s `agent-browser-check`),
 * so it is what the running browser uses, never what it may switch to.
 * Never the proxy's host: the snapshot names none.
 */
import { readFile } from 'node:fs/promises';

export type BrowserExit = 'residential' | 'direct';

/** The exit a snapshot names; undefined for no agent, an unreadable or another shape. */
export const exitOf = (text: string | undefined): BrowserExit | undefined => {
  if (text === undefined) return undefined;
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return undefined;
  }
  if (typeof parsed !== 'object' || parsed === null || !('mode' in parsed))
    return undefined;
  return parsed.mode === 'residential' || parsed.mode === 'direct'
    ? parsed.mode
    : undefined;
};

/** Reads the exit from `file` each time; none off a computer or when it can't be read. */
export const exitReader =
  (file: string | undefined) => async (): Promise<BrowserExit | undefined> =>
    file === undefined
      ? undefined
      : exitOf(await readFile(file, 'utf8').catch(() => undefined));
