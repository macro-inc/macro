import {
  type HtmlTree,
  isHidden,
  isQuoteContainer,
  isSignature,
} from '@macro-inc/email-renderer';

type EmailRule = {
  id: string;
  mode: 'skip' | 'atom';
  match: (node: Node) => boolean;
};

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
  return (
    node.matches(
      'script,style,svg,math,textarea,template,[aria-hidden="true"]'
    ) || isHidden(tree, node)
  );
}

/** The email counterpart of `translationNodeRules`: the first match wins. */
export const emailExclusionRules: readonly EmailRule[] = [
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
    match: (node) => node instanceof Element && hidden(node),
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
