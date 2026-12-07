import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
  type ElementTransformer,
  type MultilineElementTransformer,
  type TextMatchTransformer,
  type Transformer,
} from '@lexical/markdown';
import {
  $createLineBreakNode,
  $getEditor,
  $isElementNode,
  $isTextNode,
} from 'lexical';
import {
  $createDetailsNode,
  $createDetailsSummaryNode,
  $isDetailsNode,
  $isDetailsSummaryNode,
  DetailsNode,
  DetailsSummaryNode,
} from '../nodes/DetailsNode';
import { $editorTransformers } from './editorTransformers';

const REG_EXP_DETAILS_START = /^\s*<details(\s[^>]*)?>(.*)$/i;
const REG_EXP_DETAILS_END = /^(.*?)<\/details>\s*$/i;
// Skip inline code spans and escaped angle brackets while scanning for tags.
const REG_EXP_DETAILS_TAG =
  /(?<!`)(`+)(?!`).*?(?<!`)\1(?!`)|\\<|<(\/?)details(?:\s[^>]*)?>/gi;
const REG_EXP_DETAILS_END_SUFFIX = /^(?:\s*<\/details>)*\s*$/i;
const REG_EXP_SUMMARY = /^\s*<summary(?:\s[^>]*)?>([\s\S]*?)<\/summary>/i;
const REG_EXP_OPEN_ATTRIBUTE = /(?:^|\s)open(?:\s|=|$)/i;
const REG_EXP_FENCE = /^ {0,3}(`{3,}|~{3,})/;

// Lexical decodes numeric entities in Markdown text. Escape delimiter text
// before the block exporter introduces the real tags for nested toggles.
const ESCAPE_DETAILS_TEXT: TextMatchTransformer = {
  type: 'text-match',
  dependencies: [],
  regExp: /(?!)/,
  export: (node, _children, format) => {
    if (!$isTextNode(node) || node.hasFormat('code')) return null;
    const text = node.getTextContent();
    const escaped = text.replace(
      /<(?=\/?(?:details|summary)(?:\s|>))/gi,
      '&#60;'
    );
    return escaped === text ? null : format(node, escaped);
  },
};

/** A line's text up to the `</details>` that closes the outermost section. */
function consumeDetailsLine(
  line: string,
  startingDepth: number
): { closed: boolean; depth: number; text: string } {
  let depth = startingDepth;
  for (const match of line.matchAll(REG_EXP_DETAILS_TAG)) {
    if (match[2] === undefined) continue;
    if (
      match[2] === '/' &&
      !REG_EXP_DETAILS_END_SUFFIX.test(
        line.slice(match.index + match[0].length)
      )
    )
      continue;
    depth += match[2] === '/' ? -1 : 1;
    if (depth === 0) {
      return { closed: true, depth, text: line.slice(0, match.index) };
    }
  }
  return { closed: false, depth, text: line };
}

function $createDetails(
  attributes: string,
  content: string,
  transformers: Transformer[]
): DetailsNode {
  const details = $createDetailsNode(REG_EXP_OPEN_ATTRIBUTE.test(attributes));
  const summary = $createDetailsSummaryNode();
  details.append(summary);

  const summaryMatch = content.match(REG_EXP_SUMMARY);
  const body = summaryMatch ? content.slice(summaryMatch[0].length) : content;

  // GitHub labels a section without a summary "Details".
  $convertFromMarkdownString(
    summaryMatch?.[1] ?? 'Details',
    transformers.filter(
      ({ type }) => type === 'text-format' || type === 'text-match'
    ),
    summary,
    true
  );
  const lines = summary.getChildren();
  for (const [index, line] of lines.entries()) {
    if (index > 0) summary.append($createLineBreakNode());
    if ($isElementNode(line)) summary.append(...line.getChildren());
    line.remove();
  }

  const bodyMarkdown = body.trim();
  if (bodyMarkdown) {
    const bodyHolder = $createDetailsSummaryNode();
    $convertFromMarkdownString(bodyMarkdown, transformers, bodyHolder);
    details.append(...bodyHolder.getChildren());
  }
  return details;
}

/**
 * GitHub's collapsible `<details><summary>…</summary>…</details>` sections,
 * nested to any depth, as a {@link DetailsNode}. The summary and body are
 * Markdown, imported with the same transformers as the surrounding text.
 *
 * Editors without the details nodes leave these sections as Markdown text.
 */
export function createDetailsTransformer(
  transformers: () => Transformer[]
): MultilineElementTransformer {
  return {
    dependencies: [DetailsNode, DetailsSummaryNode],
    type: 'multiline-element',
    regExpStart: REG_EXP_DETAILS_START,
    regExpEnd: REG_EXP_DETAILS_END,
    handleImportAfterStartMatch: ({
      lines,
      rootNode,
      startLineIndex,
      startMatch,
    }) => {
      // Callers that don't filter transformers by node (services, SDK
      // helpers) leave `<details>` as text, as before.
      if (!$getEditor().hasNodes([DetailsNode, DetailsSummaryNode]))
        return null;
      let depth = 1;
      let fence: string | null = null;
      const content: string[] = [];
      for (let index = startLineIndex; index < lines.length; index++) {
        const line =
          index === startLineIndex ? (startMatch[2] ?? '') : lines[index];
        // Tags quoted in fenced code don't open or close a section.
        const fenceMarker = line.match(REG_EXP_FENCE)?.[1];
        if (fence) {
          if (fenceMarker?.startsWith(fence)) fence = null;
          content.push(line);
          continue;
        }
        if (fenceMarker) {
          fence = fenceMarker;
          content.push(line);
          continue;
        }
        const consumed = consumeDetailsLine(line, depth);
        depth = consumed.depth;
        content.push(consumed.text);
        if (consumed.closed) {
          rootNode.append(
            $createDetails(
              startMatch[1] ?? '',
              content.join('\n'),
              $editorTransformers(transformers())
            )
          );
          return [true, index];
        }
      }
      // Unclosed: leave the lines to the other transformers.
      return null;
    },
    replace: () => false,
    export: (node) => {
      if (!$isDetailsNode(node)) return null;
      const summaryNode = node.getFirstChild();
      let summary = '';
      const captureSummary: ElementTransformer = {
        type: 'element',
        dependencies: [],
        regExp: /(?!)/,
        replace: () => false,
        export: (child, exportChildren) => {
          if (!$isDetailsSummaryNode(child) || !child.is(summaryNode))
            return null;
          summary = exportChildren(child);
          return '';
        },
      };
      const body = $convertToMarkdownString(
        [captureSummary, ESCAPE_DETAILS_TEXT, ...transformers()],
        node
      );
      const open = node.isOpen() ? ' open' : '';
      return `<details${open}>\n<summary>${summary}</summary>\n\n${body.trim()}\n\n</details>`;
    },
  };
}
