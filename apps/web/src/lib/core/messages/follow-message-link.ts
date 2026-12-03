import {
  type Accessor,
  createEffect,
  createMemo,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import {
  scrollToRenderedTarget,
  watchReaderTakeover,
} from './scroll-to-rendered-target';

/** The message a link points at, keyed by the navigation that followed it. */
export type MessageLinkRequest = { messageId: string; key: string };

/**
 * Watches the reader from the moment each link opens. `navigation` names the
 * open link, and changes each time a link is followed, before the place it
 * points at is known. Returns whether the reader has scrolled, typed or
 * pressed since that navigation opened; a reader who has taken over is never
 * moved.
 */
export function createLinkTakeover(
  navigation: Accessor<string | undefined>
): (opened: string | undefined) => boolean {
  let takenOver: string | undefined;
  createEffect(
    on(navigation, (opened) => {
      // A link the reader follows again, even back to the same place, is a
      // new navigation: what they did during the last one doesn't carry over.
      takenOver = undefined;
      if (opened === undefined) return;
      onCleanup(
        watchReaderTakeover(() => {
          takenOver = opened;
        })
      );
    })
  );
  return (opened) => opened !== undefined && opened === takenOver;
}

/**
 * Names the navigation of a host that is handed its target directly, such as
 * a route's message id. Each change of target or request is a new navigation,
 * even back to a message visited before; `target` keeps its identity while
 * nothing about it changes.
 */
export function createTargetNavigation(
  target: Accessor<{ id: string | undefined; key: unknown }>
): Accessor<string | undefined> {
  const opened = createMemo<{ id: string | undefined; count: number }>(
    (previous) => ({ id: target().id, count: (previous?.count ?? 0) + 1 })
  );
  return () => {
    const { id, count } = opened();
    return id ? `${count}:${id}` : undefined;
  };
}

/**
 * Brings the message a link points at into view once per navigation: after
 * the host has laid out what sits above it and the message has rendered,
 * however long either takes, unless the reader takes over first. `link`
 * names the navigation as soon as the link opens; `request` names its
 * message once that is known.
 */
export function followMessageLink(options: {
  container: () => HTMLElement | undefined;
  link: Accessor<string | undefined>;
  request: Accessor<MessageLinkRequest | undefined>;
  /** False while the host still lays out content above the message. */
  ready: Accessor<boolean>;
  /** False when something else scrolls to the message, such as a sheet. */
  enabled?: () => boolean;
}) {
  const takenOver = createLinkTakeover(options.link);
  // Hosts recompute these on unrelated updates; a landing under way restarts
  // only for a new request or a change of readiness.
  const linkedMessage = createMemo(options.request, undefined, {
    equals: (a, b) => a?.key === b?.key && a?.messageId === b?.messageId,
  });
  const hostReady = createMemo(options.ready);
  let scrolledKey: string | undefined;
  createEffect(
    on([linkedMessage, hostReady], ([request, ready]) => {
      if (options.enabled?.() === false) return;
      const container = options.container();
      if (!request || !container || request.key === scrolledKey) return;
      const settle = () => {
        scrolledKey = request.key;
      };
      if (takenOver(untrack(options.link))) {
        settle();
        return;
      }
      if (!ready) {
        onCleanup(watchReaderTakeover(settle));
        return;
      }
      onCleanup(
        scrollToRenderedTarget(container, request.messageId, {
          onSettled: settle,
        })
      );
    })
  );
}
