import type { PluginFunction } from '@core/component/LexicalMarkdown/plugins/pluginManager';
import { LinkNode } from '@lexical/link';
import { $isListItemNode } from '@lexical/list';
import { $createImageNode } from '@macro-inc/lexical-core';
import {
  $isElementNode,
  $isLineBreakNode,
  $isTextNode,
  $splitNode,
  type ElementNode,
  type LexicalNode,
} from 'lexical';

/** Fenced code blocks and code spans, which hold text, never images. */
const CODE =
  /(^ {0,3}(?:`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:\n {0,3}(?:`{3,}|~{3,})[^\n]*|$)|`[^`\n]+`)/gm;

const MARKDOWN_IMAGE =
  /!\[((?:\\.|[^\]])*)\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)/g;
const HTML_IMAGE = /<img\s[^>]*>/gi;
/** `[![alt](src)](href)`: an image that links somewhere. */
const LINKED_MARKDOWN_IMAGE =
  /\[\s*(!\[(?:\\.|[^\]])*\]\(\s*<?[^)\s>]+>?(?:\s+"[^"]*")?\s*\))\s*\]\(\s*<?[^)\s>]*>?(?:\s+"[^"]*")?\s*\)/g;
/** `<a href><img></a>`: the same, in HTML. */
const LINKED_HTML_IMAGE = /<a\s[^>]*>\s*(<img\s[^>]*>)\s*<\/a\s*>/gi;

/** The entities `normalizeGithubMarkdown` decodes in attribute values. */
const ATTRIBUTE_ENTITIES: Record<string, string> = {
  '&amp;': '&',
  '&quot;': '"',
  '&#39;': "'",
  '&apos;': "'",
  '&lt;': '<',
  '&gt;': '>',
};

function decodeAttribute(value: string): string {
  return value.replace(
    /&(?:amp|quot|#39|apos|lt|gt);/g,
    (entity) => ATTRIBUTE_ENTITIES[entity] ?? entity
  );
}

function attribute(tag: string, name: string): string | undefined {
  const match = tag.match(
    new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, 'i')
  );
  const value = match?.[1] ?? match?.[2] ?? match?.[3];
  return value === undefined ? undefined : decodeAttribute(value);
}

/**
 * Comparable form of an image URL: `normalizeGithubMarkdown` percent-encodes
 * spaces and parentheses in `<img>` sources, so compare decoded.
 */
function urlKey(url: string): string {
  const trimmed = url.trim();
  try {
    return decodeURI(trimmed);
  } catch {
    return trimmed;
  }
}

/** Comparable form of link text: the importer drops `\` escapes. */
function textKey(text: string): string {
  return text.replace(/\\(.)/g, '$1').trim();
}

/** Applies `rewrite` to the parts of `markdown` outside code. */
function outsideCode(
  markdown: string,
  rewrite: (prose: string) => string
): string {
  return markdown
    .split(CODE)
    .map((part, index) => (index % 2 === 0 ? rewrite(part) : part))
    .join('');
}

/**
 * Drops the link around a linked image (`[![alt](src)](href)`,
 * `<a href><img></a>`), as GitHub shows the image itself. Run it on GitHub
 * Markdown before `normalizeGithubMarkdown`, which would otherwise leave
 * `[`, a link and `](href)` as text.
 */
export function unwrapLinkedImages(markdown: string): string {
  return outsideCode(markdown, (prose) =>
    prose.replace(LINKED_MARKDOWN_IMAGE, '$1').replace(LINKED_HTML_IMAGE, '$1')
  );
}

/**
 * The images GitHub draws in `markdown`, Markdown images and `<img>` tags
 * outside code: for each URL, the texts `normalizeGithubMarkdown` gives the
 * link it makes of the image (its alt text, or the URL when it has none).
 */
export function githubImageLinks(
  markdown: string
): ReadonlyMap<string, readonly string[]> {
  const links = new Map<string, string[]>();
  const add = (src: string, alt: string) => {
    const key = urlKey(src);
    const text = textKey(alt) || key;
    links.set(key, [...(links.get(key) ?? []), text]);
  };
  outsideCode(markdown, (prose) => {
    for (const match of prose.matchAll(MARKDOWN_IMAGE)) {
      add(match[2], match[1]);
    }
    for (const match of prose.matchAll(HTML_IMAGE)) {
      const src = attribute(match[0], 'src');
      if (src) add(src, attribute(match[0], 'alt') ?? '');
    }
    return prose;
  });
  return links;
}

/** Whether `node` holds nothing but blank text and line breaks. */
function $isBlank(node: ElementNode): boolean {
  return node
    .getChildren()
    .every(
      (child) =>
        $isLineBreakNode(child) ||
        ($isTextNode(child) && child.getTextContent().trim() === '')
    );
}

/** Whether `node` is the only content of its parent, ignoring blank text. */
function $isOnlyContent(node: LexicalNode): boolean {
  const parent = node.getParent();
  if (!parent) return false;
  return parent
    .getChildren()
    .every(
      (child) =>
        child === node ||
        ($isTextNode(child) && child.getTextContent().trim() === '')
    );
}

/**
 * Puts `image` where `link` is. A list item holds it beside its text, as the
 * importer puts an image under a list item; any other block (a paragraph, a
 * table cell's paragraph, a quote, a heading) splits around it, so text
 * before and after stays in place, and a part left blank goes.
 */
function $replaceLinkWithImage(link: LinkNode, image: LexicalNode): void {
  const parent = link.getParent();
  if (!parent) return;
  if ($isListItemNode(parent)) {
    if ($isOnlyContent(link)) {
      parent.clear();
      parent.append(image);
    } else {
      link.replace(image);
    }
    return;
  }
  if (parent.isInline() || !parent.getParent()) return;
  const [before, after] = $splitNode(parent, link.getIndexWithinParent());
  link.remove();
  after.insertBefore(image);
  for (const part of [before, after]) {
    if ($isElementNode(part) && $isBlank(part)) part.remove();
  }
}

/**
 * Renders GitHub images as images where GitHub does and our importer does
 * not. `normalizeGithubMarkdown` turns an image that is not alone on its
 * Markdown line into a link, because only a line of its own imports as an
 * image; on GitHub it is still an image, in a table cell (screenshot tables
 * in PR descriptions), beside other images, or after a caption. This turns
 * such a link back into an image when the GitHub source has an image with
 * that URL whose link would read the same. A link written as a link, even to
 * an image file, stays a link.
 *
 * `source` returns the GitHub Markdown being rendered, before normalization.
 */
export function githubImagesPlugin(
  source: () => string | null | undefined
): PluginFunction {
  let parsedSource: string | undefined;
  let imageLinks: ReadonlyMap<string, readonly string[]> = new Map();
  const currentImageLinks = () => {
    const markdown = source() ?? '';
    if (markdown !== parsedSource) {
      parsedSource = markdown;
      imageLinks = githubImageLinks(markdown);
    }
    return imageLinks;
  };

  return (editor) =>
    editor.registerNodeTransform(LinkNode, (link) => {
      const url = link.getURL();
      const key = urlKey(url);
      // An image without alt text links its URL as its text.
      const content = textKey(link.getTextContent());
      const text = urlKey(content) === key ? key : content;
      if (!currentImageLinks().get(key)?.includes(text)) return;
      const image = $createImageNode({
        srcType: 'url',
        url,
        alt: text === key ? '' : text,
      });
      $replaceLinkWithImage(link, image);
    });
}
