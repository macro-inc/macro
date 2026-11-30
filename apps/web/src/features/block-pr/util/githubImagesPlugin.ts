import type { PluginFunction } from '@core/component/LexicalMarkdown/plugins/pluginManager';
import { LinkNode } from '@lexical/link';
import { $isListItemNode } from '@lexical/list';
import { $createImageNode } from '@macro-inc/lexical-core';
import { $isParagraphNode, $isTextNode, type LexicalNode } from 'lexical';

/**
 * Comparable form of an image URL: `normalizeGithubMarkdown` percent-encodes
 * spaces and parentheses in `<img>` sources, so compare decoded.
 */
function imageKey(url: string): string {
  const trimmed = url.trim();
  try {
    return decodeURI(trimmed);
  } catch {
    return trimmed;
  }
}

/**
 * The URLs GitHub draws as images in `markdown`: Markdown images and `<img>`
 * tags, before `normalizeGithubMarkdown` rewrites any of them.
 */
export function githubImageUrls(markdown: string): ReadonlySet<string> {
  const urls = new Set<string>();
  for (const match of markdown.matchAll(
    /!\[[^\]]*\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)/g
  )) {
    urls.add(imageKey(match[1]));
  }
  for (const match of markdown.matchAll(/<img\s[^>]*>/gi)) {
    const src = match[0].match(
      /\ssrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i
    );
    const value = src?.[1] ?? src?.[2] ?? src?.[3];
    if (value) urls.add(imageKey(value.replaceAll('&amp;', '&')));
  }
  return urls;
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
 * Renders GitHub images as images where GitHub does and our importer does
 * not. `normalizeGithubMarkdown` turns an image that is not alone on its
 * Markdown line into a link, because only a line of its own imports as an
 * image; on GitHub, though, an image alone in a table cell or list item is
 * still an image (screenshot tables in PR descriptions). This turns such a
 * link back into an image when its URL was an image in the GitHub source and
 * it is the only content of its cell paragraph or list item. Links among
 * other text stay links.
 *
 * `source` returns the GitHub Markdown being rendered, before normalization.
 */
export function githubImagesPlugin(
  source: () => string | null | undefined
): PluginFunction {
  let parsedSource: string | undefined;
  let imageUrls: ReadonlySet<string> = new Set();
  const currentImageUrls = () => {
    const markdown = source() ?? '';
    if (markdown !== parsedSource) {
      parsedSource = markdown;
      imageUrls = githubImageUrls(markdown);
    }
    return imageUrls;
  };

  return (editor) =>
    editor.registerNodeTransform(LinkNode, (link) => {
      const url = link.getURL();
      if (!currentImageUrls().has(imageKey(url))) return;
      if (!$isOnlyContent(link)) return;
      const parent = link.getParent();
      const text = link.getTextContent().trim();
      const image = $createImageNode({
        srcType: 'url',
        url,
        alt: text === url ? '' : text,
      });
      if ($isParagraphNode(parent)) {
        parent.replace(image);
      } else if ($isListItemNode(parent)) {
        parent.clear();
        parent.append(image);
      }
    });
}
