/**
 * The computer's clipboard, on the X display the agent's computer shows
 * (DISPLAY, which every child inherits).
 *
 * A copied value is served by a child process that reads it from stdin
 * (never its arguments) and holds the X selection until `timeout` ends it
 * after 20 seconds (or sooner if `ttlMs` is given), or until another copy
 * replaces the selection. We do not pass `-loops 1`: Chromium sends multiple
 * X11 SelectionRequests (e.g. `TARGETS`, then `UTF8_STRING`) and Xvnc reads
 * the clipboard immediately on selection change, so `-loops 1` exits before
 * Ctrl+V pastes anything. The X server forgets a selection when its owner
 * ends, so either way the clipboard is cleared. That is also why a newer
 * clipboard is never cleared: once anyone else copies, they own the
 * selection and our child has already lost it (xclip exits when it does), so
 * ending it touches nothing of theirs. The next copy replaces ours the same
 * way.
 *
 * Before the value goes on the clipboard, the shell around it writes a mark
 * in `$HOME/state/shared/clipboard-secrets` (`/home/macro/agent/...`) that
 * holds when the value's time is up, in Unix seconds; until then the harness
 * never relays the clipboard to a person driving the screen (the guest
 * daemon's `clipboard.check`, `tooling/teammates_admin/src/guest/agent_home/clipboard.rs`).
 * The mark lasts the whole time even when the selection is replaced sooner,
 * and by the clock, so a shell frozen during a person's drive doesn't hold
 * it past then. The shell removes it after; one a killed shell left has
 * expired anyway.
 *
 * For browser fields, prefer `fillSecret` (in-process CDP injection) over
 * the clipboard; the clipboard remains for non-browser desktop fields.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Shell } from '../../context/shell.ts';
import { clipboard as limits } from './config.ts';

export type Clipboard = {
  /** Puts `value` on the clipboard until it times out (after 20 seconds, or `ttlMs` if sooner) or is replaced. */
  readonly put: (value: string, ttlMs?: number) => Promise<void>;
  /** The text on the clipboard now. Throws if there is none. */
  readonly take: () => Promise<string>;
};

/** How long a server that fails at once (no xclip, no display) takes to say so. */
const settleMs = 150;

/**
 * `timeout`'s duration, in seconds to the millisecond, never past the
 * clipboard's limit and never 0, which `timeout` takes as no limit at all.
 */
const seconds = (ttlMs: number | undefined): string =>
  String(Math.max(1, Math.floor(holdMs(ttlMs))) / 1000);

/**
 * Marks the clipboard as holding a secret until `$3` (Unix seconds) in
 * `$HOME/$1`, serves stdin with xclip for `$2` seconds (or until another
 * owner takes the selection), waits out the mark, then removes it. xclip
 * runs in the foreground (`-quiet`), so `timeout` ends the process that
 * holds the selection.
 */
export const serveScript =
  '[ -n "$HOME" ] || exit 1; mark="$HOME/$1/$$"; ' +
  'mkdir -p "$HOME/$1" && printf "%s\\n" "$3" > "$mark" || exit 1; ' +
  'timeout "$2" xclip -selection clipboard -quiet; served=$?; ' +
  'left=$(( $3 - $(date +%s) )); [ "$left" -gt 0 ] && sleep "$left"; ' +
  'rm -f "$mark"; exit "$served"';

/** How long a value stays at most, in milliseconds: `ttlMs`, never past the clipboard's limit. */
const holdMs = (ttlMs: number | undefined): number =>
  Math.min(ttlMs ?? Infinity, limits.seconds * 1000);

/**
 * When the mark's time is up, in Unix seconds: the clipboard's whole limit
 * plus `secretMarkMarginMs`, however short this value's hold. The harness
 * checks a clipboard when it relays it, which can be seconds after the VNC
 * server sent it (a slow viewer, an earlier check), and this shell starts a
 * little after `nowMs`.
 */
const markEnds = (nowMs: number): string =>
  String(
    Math.ceil(
      (nowMs + limits.seconds * 1000 + limits.secretMarkMarginMs) / 1000
    )
  );

const serve = (ttlMs: number | undefined, nowMs: number) => [
  'sh',
  '-c',
  serveScript,
  'sh',
  limits.secretMarks,
  seconds(ttlMs),
  markEnds(nowMs),
];
const read = ['xclip', '-selection', 'clipboard', '-o'];

export const xClipboard = ({
  shell,
  clock,
  ready,
}: {
  readonly shell: Pick<Shell, 'start' | 'run'>;
  readonly clock: Pick<Clock, 'sleep' | 'now'>;
  /** Waits for the display, which may still be starting (see desktop-ready.ts). */
  readonly ready: () => Promise<void>;
}): Clipboard => ({
  put: async (value, ttlMs) => {
    await ready();
    // Detached, so it outlives the script's process, which ends at once.
    const server = shell.start(serve(ttlMs, clock.now().epochMilliseconds), {
      stdin: value,
      detached: true,
    });
    const early = await Promise.race([
      server.exited,
      clock.sleep(settleMs).then(() => undefined),
    ]);
    if (early !== undefined && early !== 0)
      throw new Error(
        `couldn't put it on the clipboard: xclip exited ${early} (is xclip installed, and DISPLAY set?)`
      );
  },
  take: async () => {
    await ready();
    const ran = await shell.run(read, { timeoutMs: limits.readTimeoutMs });
    if (ran.code !== 0 || ran.stdout === '')
      throw new Error('the clipboard is empty, or holds no text');
    return ran.stdout;
  },
});
