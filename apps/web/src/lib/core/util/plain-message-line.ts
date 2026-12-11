import { markdownToPlainText } from '@macro-inc/lexical-core/utils/parsers';

/** Message text for one-line previews, with mentions, links and formatting flattened. */
export function plainMessageLine(markdown: string): string {
  // A mention chip reads as its own word, even when no space was typed after it.
  return markdownToPlainText(
    markdown.replace(
      /(<\/m-[a-z-]+-mention>)(?=[\p{L}\p{N}]|<m-[a-z-]+-mention>)/gu,
      '$1 '
    )
  )
    .split('\n')
    .map((line) =>
      line
        .trim()
        .replace(/^(?:>\s*)+/, '')
        .replace(/^(?:#{1,6}\s+|[-*+]\s+|\d+[.)]\s+)/, '')
        .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
        .replace(/(\*\*|__|~~)(\S(?:.*?\S)?)\1/g, '$2')
        .replace(/(^|[^\w*])\*(\S(?:.*?\S)?)\*(?![\w*])/g, '$1$2')
        .replace(/(^|\W)_(\S(?:.*?\S)?)_(?!\w)/g, '$1$2')
        .replace(/`([^`]*)`/g, '$1')
    )
    .join(' ')
    .replace(/\s+/g, ' ')
    .trim();
}
