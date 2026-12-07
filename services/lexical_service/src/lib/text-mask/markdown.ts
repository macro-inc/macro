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
/** Stands in for a key while a reply is parsed, so each key is a link node. */
const KEY_URL = 'https://example.com/zq/';

type Protected = {
  /** The nodes the key replaces; more than one only for a signature. */
  nodes: LexicalNode[];
  /** Only the link's destination is keyed; its label stays text. */
  link: boolean;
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

function $isCode(node: LexicalNode): node is TextNode {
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
  const title = link.getTitle();
  return title ? `${url} "${title}"` : url;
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
    } else if ($isElementNode(child)) {
      $collect(child, email, skip, found);
    }
  }
}

function $replace(item: Protected, key: string) {
  const [first, ...rest] = item.nodes;
  if (item.link) {
    const link = first as LinkNode;
    link.insertBefore($createTextNode('['));
    for (const child of link.getChildren()) link.insertBefore(child);
    link.insertBefore($createTextNode(`](${key})`));
    link.remove();
    return;
  }
  const text = $createTextNode(key);
  if ($isCode(first)) text.setFormat(first.getFormat()).toggleFormat('code');
  const parent = first.getParent();
  const block =
    $isBlock(first) &&
    ($isRootNode(parent) || parent?.getType() === 'tablecell');
  first.replace(block ? $createParagraphNode().append(text) : text);
  for (const node of rest) node.remove();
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
      found.forEach((item, index) => {
        originals.set(keys[index], item.original);
        $replace(item, textKey(keys[index]));
      });
      blocks = $getRoot()
        .getChildren()
        .map((block) => $exportMarkdown([block]));
    },
    { discrete: true }
  );
  return {
    parts: splitParts(blocks, maxPartChars, BLOCK_SEPARATOR),
    originals,
  };
}

/**
 * What a reply may not change: block kinds in order, and per block the keys,
 * links and embeds in it (in any order).
 */
function shape(markdown: string): string[] {
  const editor = newEditor();
  const out: string[] = [];
  const visit = (node: LexicalNode, bag: string[]) => {
    if ($isLinkNode(node)) {
      // A key moved out of its link's destination imports as a bare link.
      bag.push(`${$isBareLink(node) ? 'bare' : 'link'} ${node.getURL()}`);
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
    const tag =
      'getTag' in node ? String((node as { getTag(): unknown }).getTag()) : '';
    const list =
      'getListType' in node
        ? String((node as { getListType(): unknown }).getListType())
        : '';
    out.push(`<${node.getType()} ${tag}${list}>`);
    const own: string[] = [];
    for (const child of node.getChildren()) visit(child, own);
    out.push(`</${node.getType()}> ${own.sort().join(' ')}`);
  };
  editor.update(
    () => {
      $convertFromMarkdownString(markdown, ALL_TRANSFORMERS);
      for (const block of $getRoot().getChildren()) visit(block, []);
    },
    { discrete: true }
  );
  return out;
}

/**
 * The reply with keys restored, or null when it is not the sent part with
 * only text changed: every key exactly once, no unknown keys, the same block
 * kinds in the same order, and no link, image or mention markup the sent part
 * did not have.
 */
export function unmaskMarkdownPart(
  sent: string,
  reply: string,
  originals: Map<string, string>
): string | null {
  const known = new Set(originals.keys());
  const standIn = (text: string) =>
    rewriteKeys(text, known, (key) => `${KEY_URL}${key}`);
  const sentShape = shape(standIn(sent));
  const replyShape = shape(standIn(reply));
  const keysOf = (text: string) =>
    [...standIn(text).matchAll(/https:\/\/example\.com\/zq\/([A-Z2-7]+)/g)]
      .map((match) => match[1])
      .sort()
      .join(' ');
  const unknown = (text: string) =>
    rewriteKeys(text, known, () => '').match(/<\s*\/?\s*zq[a-z2-7]/gi)
      ?.length ?? 0;
  if (
    keysOf(sent) !== keysOf(reply) ||
    unknown(sent) !== unknown(reply) ||
    sentShape.join('\n') !== replyShape.join('\n')
  )
    return null;
  return rewriteKeys(reply, known, (key) => originals.get(key) ?? '');
}

export function joinMarkdownParts(parts: string[]): string {
  return parts.join(BLOCK_SEPARATOR);
}
