import type { TranslationTarget } from '../core/translation';
import { type TextRun, textTarget } from './text-target';

const OMITTED =
  'script, style, svg, math, textarea, [hidden], [aria-hidden="true"]';
const PROTECTED = 'a, code, pre, kbd, samp, [translate="no"], [data-mention]';
const BLOCK =
  /^(P|DIV|LI|H[1-6]|TD|TH|BLOCKQUOTE|SECTION|ARTICLE|FIGCAPTION|DT|DD)$/;

function isHiddenElement(node: Element): boolean {
  if (node.matches(OMITTED)) return true;
  const style = node.ownerDocument.defaultView?.getComputedStyle(node);
  return (
    style?.display === 'none' ||
    style?.visibility === 'hidden' ||
    style?.visibility === 'collapse' ||
    style?.opacity === '0' ||
    Number.parseFloat(style?.fontSize ?? '') === 0 ||
    (Number.parseFloat(style?.maxHeight ?? '') === 0 &&
      style?.overflow === 'hidden')
  );
}

/** Keep paragraph context across inline nodes without changing elements or attributes. */
export function htmlTranslationTarget(
  root: ShadowRoot | HTMLElement
): TranslationTarget {
  const runs: TextRun[] = [];
  let nextBlock = 0;
  const visit = (node: Node, block: number) => {
    if (node instanceof Text) {
      runs.push({
        text: node.data,
        block,
        replace: (value) => {
          node.data = value;
        },
      });
      return;
    }
    if (!(node instanceof Element)) return;
    if (isHiddenElement(node)) return;
    if (node.matches(PROTECTED) || node.tagName === 'BR') {
      runs.push({
        text: node.tagName === 'BR' ? '\n' : (node.textContent ?? ''),
        block,
        protected: true,
        replace: () => {},
      });
      return;
    }
    const childBlock = BLOCK.test(node.tagName) ? ++nextBlock : block;
    for (const child of node.childNodes) visit(child, childBlock);
  };
  for (const child of root.childNodes) visit(child, 0);
  return textTarget(runs);
}
