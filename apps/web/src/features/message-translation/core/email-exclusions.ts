import {
  type HtmlTree,
  isQuoteContainer,
  isSignature,
} from '@macro-inc/email-renderer';
import type { ExclusionRule } from './blocks';

const tree: HtmlTree<Node> = {
  children: (node) => node.childNodes,
  tag: (node) =>
    node instanceof Element ? node.tagName.toLowerCase() : undefined,
  text: (node) =>
    node.nodeType === Node.TEXT_NODE ? (node.textContent ?? '') : undefined,
  attr: (node, name) =>
    node instanceof Element ? node.getAttribute(name) : undefined,
};
function signatureDelimiter(node: Node): boolean {
  for (
    let sibling: Node | null = node;
    sibling;
    sibling = sibling.previousSibling
  ) {
    if (
      (sibling instanceof Element || sibling instanceof Text) &&
      sibling.textContent?.trim() === '--'
    )
      return true;
  }
  return false;
}
function outlookHistory(node: Node): boolean {
  for (
    let sibling: Node | null = node;
    sibling;
    sibling = sibling.previousSibling
  ) {
    if (
      sibling instanceof Element &&
      sibling.matches('#divRplyFwdMsg,#replyForwardMsg,.OutlookMessageHeader')
    )
      return true;
  }
  return false;
}
function hidden(node: Element): boolean {
  if (
    node.matches(
      'script,style,svg,math,textarea,template,[hidden],[aria-hidden="true"]'
    )
  )
    return true;
  const style = node.ownerDocument.defaultView?.getComputedStyle(node);
  return (
    style?.display === 'none' ||
    style?.opacity === '0' ||
    (Number.parseFloat(style?.maxHeight ?? '') === 0 &&
      style?.overflow === 'hidden')
  );
}
function visibleText(node: Text): boolean {
  const parent = node.parentElement;
  if (!parent) return true;
  const style = node.ownerDocument.defaultView?.getComputedStyle(parent);
  return (
    style?.visibility !== 'hidden' &&
    style?.visibility !== 'collapse' &&
    Number.parseFloat(style?.fontSize ?? '') !== 0
  );
}

export const emailExclusionRules: ExclusionRule<Node>[] = [
  {
    id: 'email-signature',
    mode: 'skip',
    match: (node) =>
      (node instanceof Element && isSignature(tree, node)) ||
      signatureDelimiter(node),
  },
  {
    id: 'quoted-history',
    mode: 'skip',
    match: (node) =>
      outlookHistory(node) ||
      (node instanceof Element && isQuoteContainer(tree, node, false)),
  },
  {
    id: 'hidden',
    mode: 'skip',
    match: (node) =>
      node instanceof Element
        ? hidden(node)
        : node instanceof Text && !visibleText(node),
  },
  {
    id: 'code',
    mode: 'atom',
    match: (node) =>
      node instanceof Element && node.matches('code,pre,kbd,samp'),
  },
  {
    id: 'line-break',
    mode: 'atom',
    match: (node) => node instanceof Element && node.tagName === 'BR',
  },
  {
    id: 'non-text',
    mode: 'atom',
    match: (node) =>
      node instanceof Element &&
      node.matches('img,hr,video,audio,iframe,object,canvas,input'),
  },
  {
    id: 'explicit',
    mode: 'atom',
    match: (node) =>
      node instanceof Element &&
      node.matches('[translate="no"],[data-mention]'),
  },
];
