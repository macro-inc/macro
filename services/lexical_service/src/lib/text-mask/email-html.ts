import {
  type HtmlTree,
  isHidden,
  isQuoteContainer,
  isSignature,
  outlookHistoryIndex,
  signatureDelimiterIndex,
} from '@macro-inc/email-renderer/signature';
import { findAutoLinkMatches } from '@macro-inc/lexical-core/utils/auto-link';
import { parseHTML } from 'linkedom';
import { assignKeys, rewriteKeys, splitParts, textKey } from './keys';

const ELEMENT_NODE = 1;
const TEXT_NODE = 3;
const HIDDEN_SELECTOR =
  'script,style,svg,math,textarea,template,[aria-hidden="true"]';
/** A document starts with a doctype, html or body tag; anything else is a fragment. */
const FULL_DOCUMENT =
  /^\s*(?:<!doctype[^>]*>\s*)?(?:<html[\s>][\s\S]*?)?<body[\s>]/i;
const HAS_HTML_TAG = /^\s*(?:<!doctype[^>]*>\s*)?<html[\s>]/i;
/** Parents in which a browser moves text out of the table. */
const TABLE_PARENTS = new Set([
  'colgroup',
  'table',
  'tbody',
  'tfoot',
  'thead',
  'tr',
]);
/** HTML whitespace (not U+00A0, which renders). */
const WHITESPACE = /[ \t\n\f\r]+/g;
const MARKER = /<zq([a-z2-7]+)><\/zq\1>/g;

const tree: HtmlTree<Node> = {
  children: (node) => node.childNodes,
  tag: (node) =>
    node.nodeType === ELEMENT_NODE
      ? (node as Element).tagName.toLowerCase()
      : undefined,
  text: (node) =>
    node.nodeType === TEXT_NODE ? (node.textContent ?? '') : undefined,
  attr: (node, name) =>
    node.nodeType === ELEMENT_NODE
      ? (node as Element).getAttribute(name)
      : undefined,
};

/** Signature, quoted history or hidden content, judged on the node alone. */
function isRegion(node: Node): boolean {
  if (node.nodeType !== ELEMENT_NODE) return false;
  return (
    isSignature(tree, node) ||
    isQuoteContainer(tree, node, false) ||
    isHidden(tree, node) ||
    (node as Element).matches(HIDDEN_SELECTOR)
  );
}

/**
 * The body to walk. linkedom only parses a full document correctly: given a
 * fragment it makes the first element the document element. So a fragment is
 * wrapped in an empty document's body, and a document with a body tag but no
 * html tag is wrapped in one. linkedom (htmlparser2) builds the tree as
 * written: it never moves nodes out of tables or adds missing ones.
 */
function parseBody(html: string): HTMLElement {
  const body = !FULL_DOCUMENT.test(html)
    ? parseHTML(`<!doctype html><html><head></head><body>${html}</body></html>`)
        .document.body
    : parseHTML(HAS_HTML_TAG.test(html) ? html : `<html>${html}</html>`)
        .document.body;
  // linkedom splits text at every character reference; merge it back so a
  // text node is all of its text and `a &amp; --` is not read as a delimiter.
  body.normalize();
  return body;
}

/** Index of the first child starting a `--` signature or Outlook history run. */
function runStart(parent: Node): number {
  const starts = [
    signatureDelimiterIndex(tree, parent),
    outlookHistoryIndex(tree, parent),
  ].filter((index) => index >= 0);
  return starts.length ? Math.min(...starts) : -1;
}

const tagOf = (node: Node) => tree.tag(node) ?? '';
const elements = (root: Element) => Array.from(root.querySelectorAll('*'));

/** Signatures, quoted history and hidden content, in document order. */
function regions(body: HTMLElement): Node[] {
  const found: Node[] = [];
  const visit = (parent: Node) => {
    const start = runStart(parent);
    Array.from(parent.childNodes).forEach((child, index) => {
      if ((start >= 0 && index >= start) || isRegion(child)) found.push(child);
      else if (child.nodeType === ELEMENT_NODE) visit(child);
    });
  };
  visit(body);
  return found;
}

/** Bare URLs and email addresses, split out of their text nodes. */
function links(body: HTMLElement): Text[] {
  const document = body.ownerDocument;
  const walk = document.createTreeWalker(body, 4);
  const texts: Text[] = [];
  for (let node = walk.nextNode(); node; node = walk.nextNode())
    texts.push(node as Text);
  const found: Text[] = [];
  for (const text of texts) {
    const matches = findAutoLinkMatches(text.data, 'common-tlds');
    if (!matches.length) continue;
    // linkedom has no splitText: rebuild the run as separate text nodes.
    let offset = 0;
    for (const match of matches) {
      if (match.index > offset)
        text.before(
          document.createTextNode(text.data.slice(offset, match.index))
        );
      const link = document.createTextNode(
        text.data.slice(match.index, match.lastIndex)
      );
      text.before(link);
      found.push(link);
      offset = match.lastIndex;
    }
    if (offset < text.data.length) text.data = text.data.slice(offset);
    else text.remove();
  }
  return found;
}

/** Whitespace runs to one space, or one newline if they had one; `pre` text kept. */
function collapseWhitespace(body: HTMLElement) {
  const walk = body.ownerDocument.createTreeWalker(body, 4);
  for (let node = walk.nextNode(); node; node = walk.nextNode()) {
    if (node.parentElement?.closest('pre,[style*="white-space"]')) continue;
    const text = node as Text;
    text.data = text.data.replace(WHITESPACE, (run) =>
      run.includes('\n') ? '\n' : ' '
    );
  }
}

const attributeString = (element: Element) =>
  element
    .getAttributeNames()
    .map((name) => ` ${name}=${JSON.stringify(element.getAttribute(name))}`)
    .join('');

function serialize(node: Node): string {
  return node.nodeType === ELEMENT_NODE
    ? (node as Element).outerHTML
    : String(node);
}

const markerTag = (key: string) => `zq${key.toLowerCase()}`;
const marker = (key: string) => `<${markerTag(key)}></${markerTag(key)}>`;

export type MaskedEmailHtml = {
  parts: string[];
  /** Text key to the HTML it replaced. */
  originals: Map<string, string>;
  /** `k` value to the attributes it replaced. */
  attributes: Map<string, [string, string][]>;
};

/**
 * Replaces signatures, quoted history and hidden content with one text key
 * each, collapses whitespace, keys bare URLs and email addresses, and
 * replaces every element's attributes with `k="<hash>"` (shared by identical
 * attribute sets). Keys go in as empty marker elements and become `<ZQxxxx/>`
 * only in the serialized text: an HTML parser reads `<ZQxxxx/>` as an open
 * tag. Parts split at top-level nodes.
 */
export function maskEmailHtml(
  content: string,
  maxPartChars: number
): MaskedEmailHtml {
  const body = parseBody(content);
  const document = body.ownerDocument;
  // Regions come out first, so nothing inside them is collapsed or searched.
  const keyed = regions(body);
  const stubs = keyed.map((region) => {
    const stub = document.createElement('span');
    region.parentNode?.replaceChild(stub, region);
    return stub;
  });
  collapseWhitespace(body);
  const found = links(body);
  const originals = [...keyed, ...found].map(serialize);
  const keys = assignKeys(originals, content);
  [...stubs, ...found].forEach((node, index) =>
    node.parentNode?.replaceChild(
      document.createElement(markerTag(keys[index])),
      node
    )
  );

  const attributed = elements(body).filter(
    (element) => element.getAttributeNames().length
  );
  const unique = [...new Set(attributed.map(attributeString))];
  const attributeKeys = new Map(
    assignKeys(unique).map((key, index) => [unique[index], key])
  );
  const attributes = new Map<string, [string, string][]>();
  for (const element of attributed) {
    const key = attributeKeys.get(attributeString(element)) as string;
    attributes.set(
      key,
      element
        .getAttributeNames()
        .map((name) => [name, element.getAttribute(name) ?? ''])
    );
    for (const name of element.getAttributeNames())
      element.removeAttribute(name);
    element.setAttribute('k', key);
  }

  // Only our markers: an element the content already had keeps its tag.
  const ours = new Set(keys);
  const blocks = Array.from(body.childNodes).map((node) =>
    serialize(node).replace(MARKER, (element, key: string) =>
      ours.has(key.toUpperCase()) ? textKey(key.toUpperCase()) : element
    )
  );
  return {
    parts: splitParts(blocks, maxPartChars, ''),
    originals: new Map(keys.map((key, index) => [key, originals[index]])),
    attributes,
  };
}

/** Tags with their attributes and keys, in order; text only where a browser would move it. */
function shape(body: HTMLElement): string[] {
  const out: string[] = [];
  const visit = (node: Node) => {
    for (const child of Array.from(node.childNodes)) {
      if (child.nodeType === ELEMENT_NODE) {
        const element = child as Element;
        out.push(`<${tagOf(element)}${attributeString(element)}>`);
        visit(element);
        out.push(`</${tagOf(element)}>`);
      } else if (
        child.nodeType === TEXT_NODE &&
        TABLE_PARENTS.has(tagOf(node)) &&
        /[^ \t\n\f\r]/.test(child.textContent ?? '')
      ) {
        out.push('#text');
      }
    }
  };
  visit(body);
  return out;
}

/**
 * The reply with attributes and keyed HTML restored, or null unless its
 * sequence of tags (name and `k`) and keys equals the sent part's: every key
 * exactly once, nothing extra, no text where a browser would move it out of a
 * table. Only keys this message sent are read as keys; originals go in after
 * serializing, so they are never parsed or counted.
 */
export function unmaskEmailHtmlPart(
  sent: string,
  reply: string,
  masked: MaskedEmailHtml
): string | null {
  const known = new Set(masked.originals.keys());
  const sentBody = parseBody(rewriteKeys(sent, known, marker));
  const replyBody = parseBody(rewriteKeys(reply, known, marker));
  if (shape(sentBody).join('\n') !== shape(replyBody).join('\n')) return null;
  for (const element of elements(replyBody)) {
    const key = element.getAttribute('k');
    if (key === null) continue;
    element.removeAttribute('k');
    // linkedom adds each attribute first; set them last to first.
    for (const [name, value] of [
      ...(masked.attributes.get(key) ?? []),
    ].reverse())
      element.setAttribute(name, value);
  }
  return replyBody.innerHTML.replace(
    MARKER,
    (element, key: string) => masked.originals.get(key.toUpperCase()) ?? element
  );
}
