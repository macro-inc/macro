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
    NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT,
    {
      acceptNode(node) {
        if (!(node instanceof Element)) return NodeFilter.FILTER_ACCEPT;
        if (node.matches(UNTRANSLATED_ELEMENTS))
          return NodeFilter.FILTER_REJECT;

        // Email preheaders can contain long text hidden by CSS. Prune hidden
        // subtrees so they cannot determine the detected language or be sent.
        const style = root.ownerDocument.defaultView?.getComputedStyle(node);
        if (
          style?.display === 'none' ||
          style?.visibility === 'hidden' ||
          style?.visibility === 'collapse' ||
          style?.opacity === '0' ||
          Number.parseFloat(style?.fontSize ?? '') === 0 ||
          (Number.parseFloat(style?.maxHeight ?? '') === 0 &&
            style?.overflow === 'hidden')
        ) {
          return NodeFilter.FILTER_REJECT;
        }
        return NodeFilter.FILTER_SKIP;
      },
    }
  );
  const runs: TextRun[] = [];
  let node = walker.nextNode();
  while (node) {
    const textNode = node;
    if (textNode.parentElement) {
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
