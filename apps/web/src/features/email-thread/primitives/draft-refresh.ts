import {
  isWorkingTurn,
  sessionTurn,
  subscribeSessionTurns,
  workingSessionIds,
} from '@core/agent-session/session-turn';
import { fireAndForget } from '@core/util/fireAndForget';
import { type Accessor, createEffect, on, onCleanup } from 'solid-js';

/** A return this soon after the last one reads nothing: focus moving back and forth reads once. */
export const RETURN_REFRESH_COOLDOWN_MS = 10_000;

/**
 * Reads the thread again for a reply nobody has edited in this box, when
 * someone else may have changed its draft: when the person comes back to the
 * thread, and when an agent session started from the draft's Rewrite finishes
 * a turn. A draft save pushes nothing to open threads, so the box would keep
 * the version it opened with, and the person's first edit would save over the
 * other change. The read brings a newer version, which remounts the box
 * (`seedKey` in ThreadReplyInput). An edited box keeps the person's text and
 * is never read for.
 */
export function createDraftRefresh(options: {
  /** No edit in this box yet. A working copy with unsent edits arrives as an edited draft. */
  unedited: Accessor<boolean>;
  /** The person is looking at the thread: its tab is visible and its split active. */
  present: Accessor<boolean>;
  refresh: () => Promise<void>;
  now?: () => number;
}): { followRewrite: () => void } {
  const now = options.now ?? (() => performance.now());
  const read = () =>
    fireAndForget(options.refresh(), 'email-thread.draft-refresh');

  let lastReturn = Number.NEGATIVE_INFINITY;
  createEffect(
    on(
      options.present,
      (present, wasPresent) => {
        if (!present || wasPresent !== false || !options.unedited()) return;
        if (now() - lastReturn < RETURN_REFRESH_COOLDOWN_MS) return;
        lastReturn = now();
        read();
      },
      { defer: true }
    )
  );

  // Rewrite opens an unsent agent composer, so its session has no id yet:
  // the first session to start working after the press is the one sent from
  // it. Its later turns are followed too (another pass); other agents,
  // including ones already working at the press, are not.
  let followed: string | undefined;
  let followedWorking = false;
  let busyAtPress = new Set<string>();
  let stopFollowing: (() => void) | undefined;
  onCleanup(() => stopFollowing?.());
  return {
    followRewrite: () => {
      followed = undefined;
      followedWorking = false;
      busyAtPress = new Set(workingSessionIds());
      stopFollowing ??= subscribeSessionTurns((sessionId) => {
        const working = isWorkingTurn(sessionTurn(sessionId));
        if (!followed && working && !busyAtPress.has(sessionId))
          followed = sessionId;
        if (sessionId !== followed) return;
        if (working) {
          followedWorking = true;
          return;
        }
        if (!followedWorking) return;
        followedWorking = false;
        if (options.unedited()) read();
      });
    },
  };
}
