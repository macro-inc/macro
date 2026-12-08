import { createAnimationGroup } from '@app/lib/utils/create-animation-group';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import {
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  onMount,
} from 'solid-js';

/** Keep the card in flow while its message or inline reply changes height. */
export function createMessageResizeMotion(options: {
  aboveSentReply: () => boolean;
}) {
  let card: HTMLDivElement | undefined;
  const [content, setContent] = createSignal<HTMLDivElement>();
  const motion = createAnimationGroup();
  let previousHeight = 0;
  let previousWidth = 0;
  // A send folds the cards above its reply in the same update that puts them
  // there, so only a shrink laid out in the next frames is the send's fold. A
  // card the send left open folds later, for the reader, and still moves.
  let sendFolding = false;
  let sendFoldFrame = 0;
  const endSendFold = () => {
    cancelAnimationFrame(sendFoldFrame);
    sendFolding = false;
  };
  // The flag's sources change on every thread read; only a change of its
  // value opens the window.
  const aboveSentReply = createMemo(options.aboveSentReply);
  createEffect(
    on(
      aboveSentReply,
      (above) => {
        endSendFold();
        if (!above) return;
        sendFolding = true;
        sendFoldFrame = requestAnimationFrame(() => {
          sendFoldFrame = requestAnimationFrame(endSendFold);
        });
      },
      { defer: true }
    )
  );

  onMount(() => {
    previousHeight = content()?.getBoundingClientRect().height ?? 0;
    previousWidth = content()?.getBoundingClientRect().width ?? 0;
  });
  onCleanup(() => {
    endSendFold();
    motion.cancel();
  });

  createResizeObserver(content, ({ height, width }) => {
    if (!card) return;
    const fromHeight = previousHeight;
    const widthChanged = Math.abs(width - previousWidth) > 1;
    // A send folds the cards above its reply at once: the reply appears where
    // it stays, so a click aimed at it lands.
    const foldedBySend = sendFolding && height < fromHeight;
    previousHeight = height;
    previousWidth = width;
    if (widthChanged || foldedBySend) {
      motion.cancel();
      return;
    }
    if (Math.abs(height - fromHeight) < 1) return;

    const style = getComputedStyle(card);
    const chrome =
      Number.parseFloat(style.paddingTop) +
      Number.parseFloat(style.paddingBottom) +
      Number.parseFloat(style.borderTopWidth) +
      Number.parseFloat(style.borderBottomWidth);
    const from = motion.running()
      ? card.getBoundingClientRect().height
      : fromHeight + chrome;
    motion.cancel();

    if (
      !card.animate ||
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    ) {
      return;
    }

    motion.start(
      [
        {
          target: card,
          keyframes: [
            { height: `${from}px`, overflow: 'clip', boxSizing: 'border-box' },
            {
              height: `${height + chrome}px`,
              overflow: 'clip',
              boxSizing: 'border-box',
            },
          ],
        },
      ],
      { duration: 240, easing: 'cubic-bezier(0.22, 1, 0.36, 1)', fill: 'both' },
      () => {}
    );
  });

  return {
    setCard: (element: HTMLDivElement) => {
      card = element;
    },
    setContent,
  };
}
