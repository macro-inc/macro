/**
 * Showing the agent's screen in a call: its own desktop (the display its
 * browser and computer use are on), one share at a time, started and
 * stopped by the brain's tools. With a URL, the page opens in the agent's
 * browser, in front and full screen, first. The capture and the browser are
 * ports; the real ones are in `context/share.ts`.
 *
 * What is said out loud is said by code, not the model: "I'm sharing my
 * screen." and "Stopped sharing." Everyone on the call sees whatever the
 * agent's browser is signed in to; passwords are pasted, never shown. Some
 * pages are never shown (`share-policy.ts`): a share is refused while one is
 * open, and stops when a tab goes to one, with the host said out loud.
 *
 * A share also sends the desktop's sound, as screen-share audio: its own
 * track, so it never reaches the agent's hearing.
 */

import type { Room } from '@livekit/rtc-node';
import type { ScreenFrame, ScreenShare } from '@macro-inc/sdk/calls/node';
import type { Trace, TraceSpan } from '../../agent/trace.ts';
import { fill } from '../../prompt/fill.ts';
import { hostOf } from '../browser/browse.ts';
import blockedText from './share-blocked.md' with { type: 'text' };
import { type ShareRule, shareVerdict } from './share-policy.ts';
import refusedText from './share-refused.md' with { type: 'text' };
import type { CallShare, MakeShare, ShareNeeds } from './types.ts';

/** The display's frames for the track, captured off the call's thread. */
export type FrameFeed = AsyncIterable<ScreenFrame> & {
  readonly stop: () => Promise<void>;
};

/** The browser's top-level pages, watched while a share is up. */
export type PageWatch = {
  /** The URL of every tab open when the watch began. */
  readonly open: readonly string[];
  readonly stop: () => Promise<void>;
};

/** What a page watch reports, until it is stopped. */
export type PageEvents = {
  /** A tab went to this URL: a navigation, a redirect, a route change inside the page, or a new tab. */
  readonly moved: (url: string) => void;
  /** The watch can't go on, so nothing is checked any more. */
  readonly lost: (error: unknown) => void;
};

/** The desktop's sound, published into a room until stopped. */
export type Sounding = {
  readonly stop: () => Promise<void>;
};

export type SharePorts = {
  /** Opens a page in the agent's browser, in front and full screen. */
  readonly show: (url: string) => Promise<void>;
  /** Watches the browser's tabs, so every page on screen is checked against the policy. */
  readonly pages: (events: PageEvents) => Promise<PageWatch>;
  /** Waits for the display before a capture, which may still be starting. */
  readonly ready: () => Promise<void>;
  /** Starts capturing the display. */
  readonly frames: () => FrameFeed;
  /** Publishes the desktop's sound in a room. Without it a share is silent. */
  readonly sound?: (room: Room) => Promise<Sounding>;
  /** Spans: each share's start is one, with the host and whether it went up. */
  readonly trace: Trace;
};

/** What a share looks like on the wire. 10 fps: a screen, not a video. */
export const shareSettings = {
  fps: 10,
  width: 1280,
  height: 720,
} as const;

/** What the brain is told its share tools do. Whoever builds the brain's tools uses these. */
export const shareToolDocs = {
  share_screen:
    "Show your screen in this call: your desktop, with your browser, on request or when showing beats saying it. With a url, that page opens in your browser first, in front and full screen. Everyone on the call sees what your browser is signed in to, so don't share a page with anything private on it; mail, passwords, billing, login and key pages are never shown, and a share stops on one. Drive the browser while sharing with the browser capability (openPage, snapshot, click). It's said out loud for you.",
  stop_share: 'Stop showing your screen in this call.',
} as const;

const sayWithin = 5_000;
const firstFrameWithin = 15_000;
const stoppedLine = 'Stopped sharing.';
const alreadySaid = "It's already been said out loud: don't say it again.";

/** The line can land seconds after the first frame, because the tool runs inside the agent's turn and `say` queues behind it: the wait is capped. */
const bounded = (saying: Promise<unknown>): Promise<unknown> =>
  Promise.race([
    saying,
    new Promise<void>((resolve) => setTimeout(resolve, sayWithin)),
  ]);

const message = (error: unknown): string =>
  error instanceof Error ? error.message : String(error);

/** The host as it is said: a page with no hostname is "that page". */
const spoken = (host: string): string =>
  host === '' ? 'that page' : host.slice(0, 80);

/**
 * May the agent start sharing? Never when it joined uninvited, one share at
 * a time, and never a page the policy blocks: then `host` is said out loud.
 */
export const startRule = ({
  url,
  uninvited,
  active,
}: {
  readonly url?: string;
  readonly uninvited: boolean;
  readonly active: boolean;
}):
  | { readonly ok: true }
  | { readonly ok: false; readonly rule: string; readonly host?: string } => {
  if (uninvited) return { ok: false, rule: 'uninvited' };
  if (active) return { ok: false, rule: 'already-sharing' };
  if (url === undefined) return { ok: true };

  const verdict = shareVerdict(url);
  return verdict.ok ? { ok: true } : verdict;
};

/** Holds only the newest frame: a reader that falls behind loses frames, never time. */
export const latestFrameQueue = (width: number, height: number) => {
  const state: { newest?: Uint8Array; wake?: () => void; ended: boolean } = {
    ended: false,
  };
  const end = (): void => {
    state.ended = true;
    state.newest = undefined;
    state.wake?.();
  };
  return {
    push: (data: Uint8Array): void => {
      if (state.ended) return;
      state.newest = data;
      state.wake?.();
    },
    stop: end,
    [Symbol.asyncIterator]: (): AsyncIterator<ScreenFrame> => ({
      next: async () => {
        while (state.newest === undefined && !state.ended)
          await new Promise<void>((resolve) => {
            state.wake = resolve;
          });
        const data = state.newest;
        if (state.ended || data === undefined)
          return { done: true, value: undefined };
        state.newest = undefined;
        return { done: false, value: { data, width, height, format: 'I420' } };
      },
      return: async () => {
        end();
        return { done: true, value: undefined };
      },
    }),
  };
};

/** One call's sharing. `needs` is the call; `ports` are the capture and the browser. */
export const callShare = (needs: ShareNeeds, ports: SharePorts): CallShare => {
  let feed: FrameFeed | undefined;
  let publication: ScreenShare | undefined;
  let sounding: Sounding | undefined;
  let watch: PageWatch | undefined;
  let active = false;
  let starting = false;
  let ending = false;
  // Every start and stop is a new generation: what an older one began, it abandons.
  let generation = 0;
  let stopping: Promise<void> | undefined;
  // The rule a page broke, and the generation whose share it ended.
  let blocked:
    | {
        readonly generation: number;
        readonly rule: ShareRule;
        readonly host: string;
      }
    | undefined;

  const refuse = (rule: string): string => {
    needs.emit('share.refused', { rule });
    return `Refused: ${rule}.`;
  };

  /**
   * A page the policy blocks, asked for or `open` in a tab: nothing is
   * shown, and the host is said out loud by code.
   */
  const refuseBlocked = async (
    span: TraceSpan,
    { rule, host }: { readonly rule: string; readonly host: string },
    open = false
  ): Promise<string> => {
    span.set('share.rule', rule);
    needs.emit('share.refused', { rule, host });
    await bounded(needs.say(fill(refusedText, { host: spoken(host) }))).catch(
      () => {}
    );
    return open
      ? `Refused: a tab is open on ${spoken(host)} (${rule}); close it first. ${alreadySaid}`
      : `Refused: ${rule} (${spoken(host)}). ${alreadySaid}`;
  };

  /** `line` is said instead of "Stopped sharing.", even when the share was still starting. */
  const stop = (
    reason = 'stop',
    callEnding = false,
    line?: string
  ): Promise<void> => {
    stopping ??= (async () => {
      generation++;
      ending ||= callEnding;
      const had =
        active ||
        feed !== undefined ||
        publication !== undefined ||
        sounding !== undefined;
      active = false;
      const [published, sound, source, pages] = [
        publication,
        sounding,
        feed,
        watch,
      ];
      publication = undefined;
      sounding = undefined;
      feed = undefined;
      watch = undefined;
      await Promise.allSettled([
        published?.stop(),
        sound?.stop(),
        source?.stop(),
        pages?.stop(),
      ]);
      if (had) needs.emit('share.stop', { reason });

      const said = line ?? (had ? stoppedLine : undefined);
      if (said !== undefined && !ending)
        await bounded(needs.say(said)).catch(() => {});
    })().finally(() => {
      stopping = undefined;
    });
    return stopping;
  };

  // A tab went to a blocked page: the share stops at once, before anything
  // else runs, and the host is said in place of "Stopped sharing.".
  const moved = (mine: number, url: string, parent?: string): void => {
    if (generation !== mine) return;
    const verdict = shareVerdict(url);
    if (verdict.ok) return;

    blocked = { generation: mine, rule: verdict.rule, host: verdict.host };
    needs.emit('share.blocked', { rule: verdict.rule, host: verdict.host });
    const stopped = stop(
      'blocked',
      false,
      fill(blockedText, { host: spoken(verdict.host) })
    );
    void ports.trace(
      'screen.share_blocked',
      async (span) => {
        span.set('share.host', verdict.host);
        span.set('share.rule', verdict.rule);
        await stopped;
      },
      parent
    );
  };

  // Without the watch nothing is checked, so the share doesn't go on.
  const lost = (mine: number, error: unknown, parent?: string): void => {
    if (generation !== mine) return;
    needs.emit('share.watch-lost', { error: message(error) });
    void ports.trace(
      'screen.share_watch_lost',
      () => stop('watch-lost'),
      parent
    );
  };

  /**
   * Starts this generation's page watch, then checks every open tab: the
   * refusal when one is blocked. The watch starts first, so a tab that moves
   * in between is still seen; every tab counts, not only the one in front,
   * because switching tabs isn't a navigation.
   */
  const watchTabs = async (
    span: TraceSpan,
    mine: number
  ): Promise<string | undefined> => {
    // What the watch reports later is linked to this share's span.
    const parent = span.traceparent();
    const pages = await ports.pages({
      moved: (to) => moved(mine, to, parent),
      lost: (error) => lost(mine, error, parent),
    });
    if (generation !== mine) {
      await pages.stop();
      throw new Error('stopped');
    }

    watch = pages;
    for (const verdict of pages.open.map(shareVerdict))
      if (!verdict.ok) {
        watch = undefined;
        await pages.stop();
        return refuseBlocked(span, verdict, true);
      }
    return undefined;
  };

  const start = (url?: string): Promise<string> =>
    ports.trace('screen.share', async (span) => {
      if (url !== undefined) span.set('share.host', hostOf(url));
      const said = await begin(span, url);
      span.set('share.started', active);
      return said;
    });

  const begin = async (span: TraceSpan, url?: string): Promise<string> => {
    const decision = startRule({
      url,
      uninvited: needs.uninvited,
      active: active || starting || feed !== undefined,
    });
    if (!decision.ok)
      return decision.host === undefined
        ? refuse(decision.rule)
        : refuseBlocked(span, { rule: decision.rule, host: decision.host });
    starting = true;
    const mine = ++generation;
    const current = (): boolean => generation === mine;
    const abandoned = (): Error => new Error('stopped');
    try {
      if (url !== undefined) await ports.show(url);
      if (!current()) throw abandoned();

      const refused = await watchTabs(span, mine);
      if (refused !== undefined) return refused;
      await ports.ready();
      if (!current()) throw abandoned();
      const frames = ports.frames();
      feed = frames;
      await bounded(needs.say("I'm sharing my screen."));
      if (!current()) throw abandoned();
      // publishScreen waits for a first frame, and a capture that never sends one would hold the tool forever.
      const noFrame = setTimeout(
        () => void stop('no-frames'),
        firstFrameWithin
      );
      const published = await needs
        .publish(needs.room(), frames, { fps: shareSettings.fps })
        .finally(() => clearTimeout(noFrame));
      // A stop while publishing (a blocked page, a hang-up) found nothing to unpublish.
      if (!current()) {
        await published.stop().catch(() => {});
        throw abandoned();
      }
      publication = published;
      // Sound is a bonus: a share that can't send it still shows the screen.
      if (ports.sound !== undefined)
        try {
          const sound = await ports.sound(needs.room());
          if (!current()) {
            await sound.stop();
            throw abandoned();
          }
          sounding = sound;
        } catch (error) {
          if (!current()) throw error;
          needs.emit('share.sound-failed', { error: message(error) });
        }
      active = true;
      needs.emit('share.start', {
        host: url === undefined ? '' : hostOf(url),
        sound: sounding !== undefined,
      });
      void published.stopped
        .then(() => (current() ? stop('publication-ended') : undefined))
        .catch(() => (current() ? stop('publication-error') : undefined));
      return "Sharing your screen. It's already been said out loud: don't announce it again.";
    } catch (error) {
      // A tab went to a blocked page while starting: that's been said.
      if (blocked?.generation === mine) {
        span.set('share.rule', blocked.rule);
        return `Refused: ${blocked.rule} (${spoken(blocked.host)}). ${alreadySaid}`;
      }
      needs.emit('share.failed', { error: message(error) });
      await stop('start-failed');
      return refuse('start-failed');
    } finally {
      starting = false;
    }
  };

  return {
    tools: {
      share_screen: start,
      stop_share: async () => {
        await stop();
        return stoppedLine;
      },
    },
    stop: () => stop('call-end', true),
  };
};

/** Sharing for any call, over these ports. */
export const makeShare =
  (ports: SharePorts): MakeShare =>
  (needs) =>
    callShare(needs, ports);
