import { createResizeObserver } from '@solid-primitives/resize-observer';
import { type Accessor, createEffect, onCleanup } from 'solid-js';

/**
 * The narrowest a record gets, in ems: its icon, a first letter and an
 * ellipsis. A browser keeps a cut text's first letter, so less would clip the
 * ellipsis instead.
 */
const RECORD_MIN_EM = 3;

/** The narrowest a word that gives way last gets, in ems: a letter and an ellipsis. */
const WORD_MIN_EM = 1.5;

/**
 * Lets an activity line's record give up its floor when the line can't hold
 * every floor. The line clips at its edge, and the record comes last, so a
 * record held at its floor would lose its ellipsis there and read as a whole
 * name. Instead the record's floor drops by what the line lacks, down to its
 * icon and an ellipsis, and its name ends in "…" inside the line. Short of
 * even that, the run's count after the line drops its word (`data-short`:
 * "· 4 changes" reads "· ×4", the words kept for screen readers), and only
 * then do the words marked `data-activity-gives-way-last` (a property's name
 * below its floor, or "a property") shorten, when that makes room for the
 * record's icon and ellipsis. Rechecked when the line or the record resizes
 * and when the line's words change.
 */
export function createRecordFit(
  line: Accessor<HTMLElement | undefined>,
  record: Accessor<HTMLElement | undefined>,
  count: Accessor<HTMLElement | undefined>
) {
  const fit = () => {
    const box = line();
    const target = record();
    if (!box || !target) return;
    const counted = count();
    counted?.removeAttribute('data-short');
    const lastWords = [
      ...box.querySelectorAll<HTMLElement>('[data-activity-gives-way-last]'),
    ];
    for (const element of [target, ...lastWords]) {
      element.style.removeProperty('min-width');
      element.style.removeProperty('max-width');
      element.style.removeProperty('flex-shrink');
    }
    let lacking = box.scrollWidth - box.clientWidth;
    if (lacking <= 0) return;
    const em = Number.parseFloat(getComputedStyle(target).fontSize);
    const least = RECORD_MIN_EM * em;
    if (
      counted?.isConnected &&
      target.getBoundingClientRect().width - lacking - 1 < least
    ) {
      counted.setAttribute('data-short', '');
      lacking = box.scrollWidth - box.clientWidth;
      if (lacking <= 0) return;
    }
    // scrollWidth rounds to whole pixels; one more keeps the ellipsis whole.
    const whole = target.getBoundingClientRect().width;
    const room = whole - lacking - 1;
    // A whole name narrower than the floor keeps its own width.
    const floor = Math.min(whole, Math.max(least, room));
    target.style.flexShrink = '1';
    target.style.minWidth = `${floor}px`;
    let short = floor - room;
    const spare = lastWords.map((element) =>
      Math.max(0, element.getBoundingClientRect().width - WORD_MIN_EM * em)
    );
    // Words shortened without making room for the record would only be lost.
    if (short <= 0 || spare.reduce((sum, width) => sum + width, 0) < short) {
      return;
    }
    for (const [index, element] of lastWords.entries()) {
      if (short <= 0) break;
      const given = Math.min(spare[index], short);
      const width = `${element.getBoundingClientRect().width - given}px`;
      element.style.flexShrink = '0';
      element.style.minWidth = width;
      element.style.maxWidth = width;
      short -= given;
    }
  };

  createResizeObserver(() => [line(), record()], fit);

  createEffect(() => {
    const box = line();
    if (!box) return;
    const observer = new MutationObserver(fit);
    observer.observe(box, {
      childList: true,
      characterData: true,
      subtree: true,
    });
    onCleanup(() => observer.disconnect());
  });
}
