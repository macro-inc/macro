import { type Accessor, createEffect, on, onCleanup, untrack } from 'solid-js';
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
  let scrolledKey: string | undefined;
  createEffect(
    on([options.request, options.ready], ([request, ready]) => {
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
