import type { TranslationTarget } from '../core/translation';
import { type TextRun, textTarget } from './text-target';

const OMITTED =
  'script, style, svg, math, textarea, [hidden], [aria-hidden="true"]';
const PROTECTED = 'a, code, pre, kbd, samp, [translate="no"], [data-mention]';
const BLOCK =
  /^(P|DIV|LI|H[1-6]|TD|TH|BLOCKQUOTE|SECTION|ARTICLE|FIGCAPTION|DT|DD)$/;

function isHiddenSubtree(node: Element): boolean {
  if (node.matches(OMITTED)) return true;
  const style = node.ownerDocument.defaultView?.getComputedStyle(node);
  return (
    style?.display === 'none' ||
    style?.opacity === '0' ||
    (Number.parseFloat(style?.maxHeight ?? '') === 0 &&
      style?.overflow === 'hidden')
  );
}

function isVisibleText(node: Text): boolean {
  const parent = node.parentElement;
  if (!parent) return true;
  const style = node.ownerDocument.defaultView?.getComputedStyle(parent);
  return (
    style?.visibility !== 'hidden' &&
    style?.visibility !== 'collapse' &&
    Number.parseFloat(style?.fontSize ?? '') !== 0
  );
}

/** Keep paragraph context across inline nodes without changing elements or attributes. */
export function htmlTranslationTarget(
  root: ShadowRoot | HTMLElement
): TranslationTarget {
  const runs: TextRun[] = [];
  let nextBlock = 0;
  const visit = (node: Node, block: number, protectedText = false) => {
    if (node instanceof Text) {
      if (!isVisibleText(node)) return;
      runs.push({
        text: node.data,
        block,
        protected: protectedText,
        replace: (value) => {
          node.data = value;
        },
      });
      return;
    }
    if (!(node instanceof Element) || isHiddenSubtree(node)) return;
    if (node.tagName === 'BR') {
      runs.push({ text: '\n', block, protected: true, replace: () => {} });
      return;
    }
    const childBlock = BLOCK.test(node.tagName) ? ++nextBlock : block;
    const childProtected = protectedText || node.matches(PROTECTED);
    for (const child of node.childNodes)
      visit(child, childBlock, childProtected);
  };
  for (const child of root.childNodes) visit(child, 0);
  return textTarget(runs);
}
