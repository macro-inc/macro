import type { TranslationTarget } from '../core/translation';
import { type TextRun, textTarget } from './text-target';

const UNTRANSLATED_ELEMENTS =
  'script, style, code, pre, kbd, samp, svg, math, textarea, [translate="no"], [data-mention], [hidden], [aria-hidden="true"]';

/** Walk the renderer's sanitized shadow tree, retaining the original text nodes. */
export function htmlTranslationTarget(
  root: ShadowRoot | HTMLElement
): TranslationTarget {
  const walker = root.ownerDocument.createTreeWalker(
    root,
    NodeFilter.SHOW_TEXT
  );
  const runs: TextRun[] = [];
  let node = walker.nextNode();
  while (node) {
    const textNode = node;
    const parent = textNode.parentElement;
    if (parent && !parent.closest(UNTRANSLATED_ELEMENTS)) {
      const original = textNode.textContent ?? '';
      runs.push({
        text: original,
        replace: (value) => {
          textNode.textContent = value;
        },
      });
    }
    node = walker.nextNode();
  }
  return textTarget(runs);
}
