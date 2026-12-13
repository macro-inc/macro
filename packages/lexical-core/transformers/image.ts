import { $isLinkNode } from '@lexical/link';
import { $isListItemNode, $isListNode, ListItemNode } from '@lexical/list';
import type {
  ElementTransformer,
  TextMatchTransformer,
} from '@lexical/markdown';
import { $isHeadingNode, $isQuoteNode } from '@lexical/rich-text';
import {
  $createTextNode,
  $findMatchingParent,
  $isParagraphNode,
  type ElementNode,
  type LexicalNode,
} from 'lexical';
import {
  $createImageNode,
  $isImageNode,
  ImageNode,
  parseImageAlign,
  parseImageCrop,
} from '../nodes/ImageNode';
import { inlineImageTag } from '../utils/media';
import {
  replaceElementWithUnknownMention,
  UnknownMentionNode,
} from './unknownFallback';

// Internal transformer for images with constrained dimensions
export const I_IMAGE_CONSTRAINED: ElementTransformer = {
  dependencies: [ImageNode, UnknownMentionNode],
  type: 'element',
  regExp: /^\s*<m-image>(.*?)<\/m-image>\s*$/,
  export: (node: LexicalNode) => {
    if (!$isImageNode(node)) return null;
    if (node.getSrcType() === 'local') return null;
    if (!node.getUrl()) return null;

    const constrainedWidth = node.getConstrainedWidth();
    const constrainedHeight = node.getConstrainedHeight();
    const align = node.getAlign();
    const crop = node.getCrop();
    // Only a plain URL image is fully described by `![alt](url)`; an
    // uploaded one needs its source type and id, a placed or cropped one its
    // alignment and crop, and alt text `![alt]` can't hold (brackets, line
    // breaks) the full form.
    if (
      constrainedWidth == null &&
      constrainedHeight == null &&
      align == null &&
      crop == null &&
      node.getScale() === 1 &&
      node.getSrcType() === 'url' &&
      !node.getId() &&
      markdownAltText(node.getAlt()) === node.getAlt()
    ) {
      return null;
    }

    const data = JSON.stringify({
      url: node.getUrl(),
      alt: node.getAlt() || '',
      srcType: node.getSrcType(),
      id: node.getId(),
      width: node.getWidth(),
      height: node.getHeight(),
      scale: node.getScale(),
      constrainedWidth,
      constrainedHeight,
      align,
      crop,
    });

    // JSON keeps U+2028 and U+2029 literal, and the import pattern's `.`
    // stops at them; escaped, the tag stays on one line.
    return `<m-image>${data.replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029')}</m-image>`;
  },
  replace: (parent: ElementNode, _, match: string[], isImport: boolean) => {
    try {
      const data = JSON.parse(match[1] ?? '');
      if (!data.url) throw new Error('Missing url field');

      const imageNode = $createImageNode({
        srcType: data.srcType || 'url',
        url: data.url,
        alt: data.alt || '',
        id: data.id || '',
        width: data.width || 0,
        height: data.height || 0,
        scale: data.scale || 1,
        constrainedWidth: data.constrainedWidth ?? undefined,
        constrainedHeight: data.constrainedHeight ?? undefined,
        align: parseImageAlign(data.align),
        crop: parseImageCrop(data.crop),
      });
      if (isImport && $appendToPrecedingListItem(parent, imageNode, match)) {
        return;
      }
      parent.replace(imageNode);
    } catch (e) {
      console.error('Failed to parse m-image:', e);
      replaceElementWithUnknownMention(parent, 'Unknown Image');
    }
  },
};

// Standard markdown image transformer (for simple images without constraints)
export const IMAGE: ElementTransformer = {
  dependencies: [ImageNode],
  type: 'element',
  export: (node: LexicalNode) => {
    if (!$isImageNode(node)) return null;
    if (node.getSrcType() === 'local') return null;
    if (!node.getUrl()) return null;

    const altText = markdownAltText(node.getAlt());
    const url = node.getUrl();
    return `![${altText}](${url})`;
  },
  regExp: /!\[([^\]]*)\]\(([^)\s]+)(?:\s"([^"]*)"\s*)?\)$/,
  replace: (node, _, match, isImport) => {
    const [, altText, imageUrl] = match;
    const imageNode = $createImageNode({
      srcType: 'url',
      url: imageUrl,
      alt: altText || '',
      width: 0,
      height: 0,
      id: '',
    });
    if (isImport && $appendToPrecedingListItem(node, imageNode, match)) return;
    node.replace(imageNode);
  },
};

/** An `<m-inline-image>` tag, which may share its line with text or sit in a link. */
const INLINE_IMAGE_TAG =
  /<m-inline-image>(\{(?:(?!<\/?m-)[^\n])*?\})<\/m-inline-image>/;

/**
 * An image inside a line of text, a link or a table cell: the
 * `<m-inline-image>` tag the GitHub Markdown normalizer writes for an image
 * that does not stand on a line of its own. Its body is the `<m-image>` JSON.
 * The image node sits inside the paragraph, link or cell, where static
 * rendering shows it inline.
 */
export const INLINE_IMAGE: TextMatchTransformer = {
  dependencies: [ImageNode],
  type: 'text-match',
  importRegExp: INLINE_IMAGE_TAG,
  regExp: new RegExp(`${INLINE_IMAGE_TAG.source}$`),
  export: (node) => {
    if (!$isImageNode(node) || node.getSrcType() !== 'url') return null;
    if (!$isInlineImageParent(node.getParent())) return null;
    return inlineImageTag({
      url: node.getUrl(),
      alt: node.getAlt() || '',
      constrainedWidth: node.getConstrainedWidth(),
      constrainedHeight: node.getConstrainedHeight(),
    });
  },
  replace: (textNode, match) => {
    try {
      const data = JSON.parse(match[1] ?? '');
      if (typeof data.url !== 'string' || !data.url) {
        throw new Error('Missing url field');
      }
      const width = positiveSize(data.width);
      const height = positiveSize(data.height);
      textNode.replace(
        $createImageNode({
          srcType: 'url',
          url: data.url,
          alt: typeof data.alt === 'string' ? data.alt : '',
          id: '',
          width: width && height ? width : 0,
          height: width && height ? height : 0,
          constrainedWidth: positiveSize(data.constrainedWidth),
          constrainedHeight: positiveSize(data.constrainedHeight),
        })
      );
    } catch (e) {
      console.error('Failed to parse m-inline-image:', e);
      textNode.replace($createTextNode(textNode.getTextContent()));
    }
  },
};

function positiveSize(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) && value > 0
    ? value
    : undefined;
}

/** Whether an image under `parent` sits among inline content. */
function $isInlineImageParent(parent: LexicalNode | null): boolean {
  return (
    $isParagraphNode(parent) ||
    $isLinkNode(parent) ||
    $isHeadingNode(parent) ||
    $isQuoteNode(parent)
  );
}

/**
 * Alt text as `![alt](url)` can hold it: one line, without brackets.
 * The import pattern reads up to the first `]`, so a bracket drops it.
 */
function markdownAltText(alt: string): string {
  return alt.replace(/\s+/g, ' ').replace(/[[\]]/g, '').trim();
}

/**
 * An image line indented under a list belongs to the list item above it, as
 * {@link listItemImage} exports it. Moves the image into that item and drops
 * the line's paragraph, so the list stays one list.
 */
function $appendToPrecedingListItem(
  paragraph: ElementNode,
  image: ImageNode,
  match: string[]
): boolean {
  // Lexical passes the RegExp match, which keeps the whole line.
  if (!('input' in match) || typeof match.input !== 'string') return false;
  const line = match.input;
  const imageStart = line.length - line.trimStart().length;
  if (imageStart === 0 || imageStart !== line.indexOf(match[0].trimStart())) {
    return false;
  }
  const list = paragraph.getPreviousSibling();
  if (!$isListNode(list)) return false;
  const lastDescendant = list.getLastDescendant();
  const item = lastDescendant
    ? $findMatchingParent(lastDescendant, $isListItemNode)
    : list.getLastChild();
  if (!$isListItemNode(item)) return false;
  item.append(image);
  paragraph.remove();
  return true;
}

/**
 * Exports an image inside a list item on its own line, indented to the item's
 * text, so Markdown keeps it in the item and the list unbroken. Lexical runs
 * element transformers only on top-level nodes, so list children need a
 * text-match export.
 */
export function listItemImage(
  ...imageTransformers: ElementTransformer[]
): TextMatchTransformer {
  return {
    dependencies: [ImageNode, ListItemNode],
    type: 'text-match',
    regExp: /$^/,
    export: (node) => {
      if (!$isImageNode(node)) return null;
      const item = node.getParent();
      if (!$isListItemNode(item)) return null;
      for (const transformer of imageTransformers) {
        const markdown = transformer.export?.(node, () => '');
        if (markdown != null) {
          return `\n${' '.repeat(listItemTextIndent(item))}${markdown}`;
        }
      }
      return null;
    },
  };
}

// Lexical's list export indents each nesting level by this many spaces.
const LIST_INDENT_SIZE = 2;

/** Columns before a list item's text in Lexical's list export. */
function listItemTextIndent(item: ListItemNode): number {
  const list = item.getParent();
  if (!$isListNode(list)) return 0;
  let depth = 0;
  let ancestor = list.getParent();
  while ($isListItemNode(ancestor)) {
    depth++;
    ancestor = ancestor.getParent()?.getParent() ?? null;
  }
  const marker =
    list.getListType() === 'number' ? `${item.getValue()}. ` : '- ';
  return depth * LIST_INDENT_SIZE + marker.length;
}
