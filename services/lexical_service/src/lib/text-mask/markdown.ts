import { createHeadlessEditor } from '@lexical/headless';
import { $isAutoLinkNode, $isLinkNode, type LinkNode } from '@lexical/link';
import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
} from '@lexical/markdown';
import {
  ALL_TRANSFORMERS,
  INTERNAL_TRANSFORMERS,
  NodeReplacements,
  SupportedNodeTypes,
} from '@macro-inc/lexical-core';
import { findAutoLinkMatches } from '@macro-inc/lexical-core/utils/auto-link';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $isDecoratorNode,
  $isElementNode,
  $isLineBreakNode,
  $isRootNode,
  $isTextNode,
  type ElementNode,
  type LexicalNode,
  ParagraphNode,
  type TextNode,
} from 'lexical';
import { InvalidRequestError } from '../error-handler';
import { $deepCopyNode } from '../markdown';
import { assignKeys, rewriteKeys, splitParts, textKey } from './keys';

/**
 * Elements whose text is translated in place. Any other element, every
 * decorator (mentions, images, embeds) and every special text node is
 * replaced by one key.
 */
const STRUCTURE = new Set([
  'heading',
  'link',
  'list',
  'listitem',
  'paragraph',
  'quote',
  'table',
  'tablecell',
  'tablerow',
  'task-list',
]);
const BLOCK_SEPARATOR = '\n\n';
/** Stands in for a link destination key while a part is parsed. */
const KEY_URL = 'https://example.com/zq/';

type Protected = {
  /** The nodes the key replaces; more than one only for a signature. */
  nodes: LexicalNode[];
  /** Only the link's destination is keyed; its label stays text. */
  link: boolean;
  /** Only the first `marker` characters of a text node are keyed. */
  marker?: number;
  original: string;
};

function newEditor() {
  return createHeadlessEditor({
    nodes: [...SupportedNodeTypes, ...NodeReplacements],
    onError: (error) => {
      throw error;
    },
  });
}

/**
 * Internal Markdown of nodes: each block as a top-level block, a run of
 * inline nodes as one paragraph, separated as top-level blocks are.
 */
function $exportMarkdown(nodes: LexicalNode[]): string {
  const blocks: LexicalNode[][] = [];
  let inline: LexicalNode[] | undefined;
  for (const node of nodes) {
    if ($isBlock(node)) {
      inline = undefined;
      blocks.push([node]);
    } else if (inline) {
      inline.push(node);
    } else {
      inline = [node];
      blocks.push(inline);
    }
  }
  return blocks
    .map(([first, ...rest]) => {
      const pseudoRoot = new ParagraphNode();
      if ($isBlock(first)) pseudoRoot.append($deepCopyNode(first));
      else
        pseudoRoot.append(
          new ParagraphNode().append(
            ...[first, ...rest].map((node) => $deepCopyNode(node))
          )
        );
      return exportRoot(pseudoRoot);
    })
    .join(BLOCK_SEPARATOR);
}

function $isBlock(node: LexicalNode): boolean {
  return ($isElementNode(node) || $isDecoratorNode(node)) && !node.isInline();
}

function exportRoot(node: ElementNode): string {
  // See https://github.com/facebook/lexical/issues/4271
  return $convertToMarkdownString([...INTERNAL_TRANSFORMERS], node).replace(
    /\n\n\n \n\n\n/gm,
    '\n\n \n\n'
  );
}

function $isCode(node: LexicalNode): boolean {
  return $isTextNode(node) && node.hasFormat('code');
}

function $isProtected(node: LexicalNode, email: boolean): boolean {
  if ($isDecoratorNode(node) || $isLinkNode(node)) return true;
  if ($isElementNode(node))
    return (
      !STRUCTURE.has(node.getType()) || (email && node.getType() === 'quote')
    );
  if ($isLineBreakNode(node)) return false;
  return !$isTextNode(node) || node.getType() !== 'text' || $isCode(node);
}

/** Inline code keeps its other formats outside the key. */
function $originalOf(node: LexicalNode): string {
  if (!$isCode(node)) return $exportMarkdown([node]);
  const code = $createTextNode(node.getTextContent()).setFormat('code');
  return exportRoot(
    new ParagraphNode().append(new ParagraphNode().append(code))
  );
}

/** A link whose label is its own address, as an autolink imports. */
function $isBareLink(link: LinkNode): boolean {
  const label = link.getTextContent();
  const [match] = findAutoLinkMatches(label, 'common-tlds');
  return match?.index === 0 && match.lastIndex === label.length;
}

function linkDestination(link: LinkNode): string {
  const url = link.getURL().replace(/\(/g, '%28').replace(/\)/g, '%29');
  const title = link.getTitle()?.replace(/"/g, '\\"');
  return title ? `${url} "${title}"` : url;
}

/**
 * Text the importer would read as a block at the start of a line (`# `, `> `,
 * `- `, `1. `): Lexical's export writes it unescaped, so it is keyed with its
 * escape.
 */
const LINE_START_MARKER = /^(?:#{1,6}(?=\s|$)|>|[-+*](?=\s)|\d+[.)](?=\s|$))/;

function $lineStartMarker(node: LexicalNode): string | undefined {
  if (!$isTextNode(node) || node.getType() !== 'text' || $isCode(node)) return;
  const previous = node.getPreviousSibling();
  if (previous && !$isLineBreakNode(previous)) return;
  return LINE_START_MARKER.exec(node.getTextContent())?.[0];
}

const escapeMarker = (marker: string) =>
  /^\d/.test(marker) ? marker.replace(/[.)]$/, '\\$&') : `\\${marker}`;

/**
 * `<` and entity-like `&` as entities, which the importer reads back as
 * text; Lexical's export writes them raw, where they would become markup.
 * Not in table cells, which keep entities as text.
 */
function $escapeText(root: ElementNode, generated: Set<string>) {
  const visit = (node: LexicalNode) => {
    // Table cells do not decode entities; the round-trip guard covers them.
    if ($isElementNode(node)) {
      if (node.getType() !== 'tablecell') node.getChildren().forEach(visit);
    } else if (
      $isTextNode(node) &&
      node.getType() === 'text' &&
      !$isCode(node) &&
      !generated.has(node.getKey())
    )
      node.setTextContent(
        node
          .getTextContent()
          .replace(/&(?=(?:amp|nbsp|lt|gt|quot|copy|reg|trade);)/gi, '&amp;')
          .replace(/</g, '&lt;')
      );
  };
  visit(root);
}

/**
 * An email's `--` signature: from a `--` line at the start of a line in a
 * top-level paragraph to the end of the message.
 */
function $signature(): LexicalNode[] {
  const blocks = $getRoot().getChildren();
  for (const [index, block] of blocks.entries()) {
    if (!$isElementNode(block)) continue;
    const start = block
      .getChildren()
      .findIndex(
        (child, position, children) =>
          $isTextNode(child) &&
          child.getTextContent().trim() === '--' &&
          (position === 0 || $isLineBreakNode(children[position - 1])) &&
          (position === children.length - 1 ||
            $isLineBreakNode(children[position + 1]))
      );
    if (start >= 0)
      return [...block.getChildren().slice(start), ...blocks.slice(index + 1)];
  }
  return [];
}

function $collect(
  parent: ElementNode,
  email: boolean,
  skip: Set<string>,
  found: Protected[]
) {
  for (const child of parent.getChildren()) {
    if (skip.has(child.getKey())) continue;
    if ($isLinkNode(child) && !$isAutoLinkNode(child) && !$isBareLink(child)) {
      found.push({
        nodes: [child],
        link: true,
        original: linkDestination(child),
      });
      $collect(child, email, skip, found);
    } else if ($isProtected(child, email)) {
      found.push({ nodes: [child], link: false, original: $originalOf(child) });
    } else if ($lineStartMarker(child)) {
      const marker = $lineStartMarker(child) as string;
      found.push({
        nodes: [child],
        link: false,
        marker: marker.length,
        original: escapeMarker(marker),
      });
    } else if ($isElementNode(child)) {
      $collect(child, email, skip, found);
    }
  }
}

/** Replaces the item with its key; returns the text nodes it created. */
function $replace(item: Protected, key: string): LexicalNode[] {
  const [first, ...rest] = item.nodes;
  if (item.link) {
    const link = first as LinkNode;
    const open = $createTextNode('[');
    const close = $createTextNode(`](${key})`);
    link.insertBefore(open);
    for (const child of link.getChildren()) link.insertBefore(child);
    link.insertBefore(close);
    link.remove();
    return [open, close];
  }
  const text = $createTextNode(key);
  if (item.marker !== undefined) {
    const node = first as TextNode;
    text.setFormat(node.getFormat());
    const [head] =
      item.marker < node.getTextContentSize()
        ? node.splitText(item.marker)
        : [node];
    head.replace(text);
    return [text];
  }
  if ($isCode(first))
    text.setFormat((first as TextNode).getFormat()).toggleFormat('code');
  const parent = first.getParent();
  const block =
    $isRootNode(parent) ||
    ($isBlock(first) && parent?.getType() === 'tablecell');
  first.replace(block ? $createParagraphNode().append(text) : text);
  for (const node of rest) node.remove();
  return [text];
}

export type MaskedMarkdown = {
  parts: string[];
  /** Key (without `<ZQ` and `/>`) to the Markdown it replaced. */
  originals: Map<string, string>;
};

/**
 * Parses Macro Markdown with the app's transformers and replaces what a model
 * must not change with `<ZQxxxx/>` keys: mentions and other embeds, inline
 * code, code blocks, images, autolinks, email addresses and link destinations
 * (`[label](<ZQxxxx/>)`); for email also `>` quotes and the `--` signature.
 * Parts split at top-level blocks.
 */
export function maskMarkdown(
  content: string,
  maxPartChars: number,
  email: boolean
): MaskedMarkdown {
  const editor = newEditor();
  let blocks: string[] = [];
  const originals = new Map<string, string>();
  editor.update(
    () => {
      $convertFromMarkdownString(content, ALL_TRANSFORMERS);
      const found: Protected[] = [];
      const signature = email ? $signature() : [];
      const skip = new Set(signature.map((node) => node.getKey()));
      $collect($getRoot(), email, skip, found);
      if (signature.length)
        found.push({
          nodes: signature,
          link: false,
          original: $exportMarkdown(signature),
        });
      const keys = assignKeys(
        found.map((item) => item.original),
        content
      );
      const generated = new Set<string>();
      found.forEach((item, index) => {
        originals.set(keys[index], item.original);
        for (const node of $replace(item, textKey(keys[index])))
          generated.add(node.getKey());
      });
      $escapeText($getRoot(), generated);
      blocks = $getRoot()
        .getChildren()
        .map((block) => $exportMarkdown([block]));
    },
    { discrete: true }
  );
  const masked = {
    parts: splitParts(blocks, maxPartChars, BLOCK_SEPARATOR),
    originals,
  };
  assertRoundTrip(content, masked);
  return masked;
}

/** Element fields that follow from its text rather than its markup. */
const TEXT_DERIVED = [
  'children',
  'direction',
  'indent',
  'textFormat',
  'textStyle',
  'version',
];
/** A key in prose while a part is parsed: no punctuation, so it never joins a link. */
const KEY_TOKEN = /0ZQ([A-Z2-7]+)0/g;

/**
 * Keys as the importer should see them: a link destination as a URL (so the
 * link stays a link), any other key as a plain word.
 */
function standIn(text: string, known: ReadonlySet<string>): string {
  return rewriteKeys(text, known, (key, offset, spelling) =>
    text.slice(offset - 2, offset) === '](' &&
    text[offset + spelling.length] === ')'
      ? `${KEY_URL}${key}`
      : `0ZQ${key}0`
  );
}

/**
 * What a reply may not change: blocks in order with their markup fields, and
 * per block the keys, links and embeds in it (in any order).
 */
function shape(markdown: string): string[] {
  const editor = newEditor();
  const out: string[] = [];
  const keys: string[] = [];
  const visit = (node: LexicalNode, bag: string[]) => {
    if ($isTextNode(node))
      for (const [, key] of node.getTextContent().matchAll(KEY_TOKEN)) {
        // A key wrapped in code would show its original as raw markup.
        bag.push(`${$isCode(node) ? 'code' : 'key'} ${key}`);
        keys.push(key);
      }
    if ($isLinkNode(node)) {
      // Lexical's export writes `(` and `)` in URLs as %28 and %29.
      const url = node.getURL().replace(/\(/g, '%28').replace(/\)/g, '%29');
      if (url.startsWith(KEY_URL)) keys.push(url.slice(KEY_URL.length));
      bag.push(`${$isBareLink(node) ? 'bare' : 'link'} ${url}`);
    } else if (
      $isDecoratorNode(node) ||
      ($isTextNode(node) && node.getType() !== 'text')
    ) {
      bag.push(node.getType());
      return;
    }
    if (!$isElementNode(node)) return;
    if ($isLinkNode(node) || node.isInline()) {
      for (const child of node.getChildren()) visit(child, bag);
      return;
    }
    const fields: Record<string, unknown> = { ...node.exportJSON() };
    for (const field of TEXT_DERIVED) delete fields[field];
    out.push(`<${JSON.stringify(fields)}>`);
    const own: string[] = [];
    for (const child of node.getChildren()) visit(child, own);
    out.push(`</${node.getType()}> ${own.sort().join(' ')}`);
  };
  editor.update(
    () => {
      $convertFromMarkdownString(markdown, ALL_TRANSFORMERS);
      for (const block of $getRoot().getChildren()) {
        const top: string[] = [];
        visit(block, top);
        if (top.length) out.push(`top ${top.join(' ')}`);
      }
    },
    { discrete: true }
  );
  // Each key must parse as exactly one key or link destination: one hidden
  // in code or a title is missing here.
  out.push(`keys ${keys.sort().join(' ')}`);
  return out;
}

/**
 * The reply with keys restored, or null when it is not the sent part with
 * only text changed: every key exactly once, no unknown keys, the same blocks
 * in the same order, and no link, image or mention markup the sent part did
 * not have.
 */
export function unmaskMarkdownPart(
  sent: string,
  reply: string,
  originals: Map<string, string>
): string | null {
  const known = new Set(originals.keys());
  const keysOf = (text: string) => {
    const keys: string[] = [];
    rewriteKeys(text, known, (key) => {
      keys.push(key);
      return '';
    });
    return keys.sort().join(' ');
  };
  const unknown = (text: string) =>
    rewriteKeys(text, known, () => '').match(/<\s*\/?\s*zq[a-z2-7]/gi)
      ?.length ?? 0;
  // A reply may not write the stand-ins itself.
  const forged = (text: string) =>
    text.match(/0ZQ[A-Z2-7]+0|example\.com\/zq\//gi)?.length ?? 0;
  if (
    keysOf(sent) !== keysOf(reply) ||
    unknown(sent) !== unknown(reply) ||
    forged(sent) !== forged(reply) ||
    shape(standIn(sent, known)).join('\n') !==
      shape(standIn(reply, known)).join('\n')
  )
    return null;
  return rewriteKeys(reply, known, (key) => originals.get(key) ?? '');
}

/**
 * Throws unless the parts, restored unchanged, import as the content does:
 * Lexical's export does not escape everything the importer reads as markup.
 */
function assertRoundTrip(content: string, masked: MaskedMarkdown) {
  const known = new Set(masked.originals.keys());
  const restored = joinMarkdownParts(
    masked.parts.map((part) =>
      rewriteKeys(part, known, (key) => masked.originals.get(key) ?? '')
    )
  );
  if (shape(restored).join('\n') !== shape(content).join('\n'))
    throw new InvalidRequestError('content does not survive masking');
}

export function joinMarkdownParts(parts: string[]): string {
  return parts.join(BLOCK_SEPARATOR);
}
