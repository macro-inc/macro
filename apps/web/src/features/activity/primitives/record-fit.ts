import { createResizeObserver } from '@solid-primitives/resize-observer';
import { type Accessor, createEffect, onCleanup } from 'solid-js';

/** The narrowest a record gets, in ems: its icon and an ellipsis. */
const RECORD_MIN_EM = 2.5;

/**
 * Lets an activity line's record give up its floor when the line can't hold
 * every floor. The line clips at its edge, and the record comes last, so a
 * record held at its floor would lose its ellipsis there and read as a whole
 * name. Instead the record's floor drops by what the line lacks, down to its
 * icon and an ellipsis, and its name ends in "…" inside the line. Only then
 * do the words marked `data-activity-gives-way-last` (a property's name
 * below its floor, or "a property") shorten, when that makes room for the
 * record's icon and ellipsis. Rechecked when the line or the record resizes
 * and when the line's words change.
 */
export function createRecordFit(
  line: Accessor<HTMLElement | undefined>,
  record: Accessor<HTMLElement | undefined>
) {
  const fit = () => {
    const box = line();
    const target = record();
    if (!box || !target) return;
    const lastWords = [
      ...box.querySelectorAll<HTMLElement>('[data-activity-gives-way-last]'),
    ];
    for (const element of [target, ...lastWords]) {
      element.style.removeProperty('min-width');
      element.style.removeProperty('max-width');
      element.style.removeProperty('flex-shrink');
    }
    const lacking = box.scrollWidth - box.clientWidth;
    if (lacking <= 0) return;
    const least =
      RECORD_MIN_EM * Number.parseFloat(getComputedStyle(target).fontSize);
    // scrollWidth rounds to whole pixels; one more keeps the ellipsis whole.
    const room = target.getBoundingClientRect().width - lacking - 1;
    target.style.flexShrink = '1';
    target.style.minWidth = `${Math.max(least, room)}px`;
    let short = least - room;
    const widths = lastWords.map(
      (element) => element.getBoundingClientRect().width
    );
    // Words shortened without making room for the record would only be lost.
    if (short <= 0 || widths.reduce((sum, width) => sum + width, 0) < short) {
      return;
    }
    for (const [index, element] of lastWords.entries()) {
      if (short <= 0) break;
      const width = widths[index];
      const given = Math.min(width, short);
      element.style.minWidth = '0';
      element.style.maxWidth = `${width - given}px`;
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
