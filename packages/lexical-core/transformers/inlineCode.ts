import {
  CODE,
  type MultilineElementTransformer,
  type TextMatchTransformer,
} from '@lexical/markdown';
import {
  $createTextNode,
  $isTextNode,
  IS_CODE,
  type LexicalNode,
} from 'lexical';
import { $readExportText } from './markdownExportSelection';

export function isEscaped(source: string, index: number): boolean {
  let start = index;
  while (source[start - 1] === '\\') start--;
  return (index - start) % 2 === 1;
}

const BACKTICKS = /`+/g;

/** Equal-length fences delimit literal code, including backslashes and backticks. */
export function* codeSpans(source: string) {
  const fences = [...source.matchAll(BACKTICKS)];
  const nextByLength = new Map<number, number>();
  const closers: (number | undefined)[] = [];
  for (let index = fences.length - 1; index >= 0; index--) {
    const fence = fences[index];
    const length = fence[0].length;
    const openingLength = length - Number(isEscaped(source, fence.index));
    closers[index] = nextByLength.get(openingLength);
    nextByLength.set(length, index);
  }
  for (let index = 0; index < fences.length; index++) {
    const closer = closers[index];
    if (closer === undefined) continue;
    const opening = fences[index];
    const closing = fences[closer];
    yield {
      start: opening.index + Number(isEscaped(source, opening.index)),
      content: source.slice(opening.index + opening[0].length, closing.index),
      end: closing.index + closing[0].length,
    };
    index = closer;
  }
}

export function maskInlineCode(source: string): string {
  if (!source.includes('`')) return source;
  const parts = [];
  let offset = 0;
  for (const { start, end } of codeSpans(source)) {
    parts.push(source.slice(offset, start), 'x'.repeat(end - start));
    offset = end;
  }
  return parts.length ? parts.join('') + source.slice(offset) : source;
}

class CodeSpanRegExp extends RegExp {
  override exec(source: string): RegExpExecArray | null {
    const span = codeSpans(source).next().value;
    if (!span) return null;
    let { content } = span;
    // CommonMark trims one padding space on both sides unless all are spaces.
    if (
      content.startsWith(' ') &&
      content.endsWith(' ') &&
      /[^ ]/.test(content)
    ) {
      content = content.slice(1, -1);
    }
    const groups: [string, string] = [
      source.slice(span.start, span.end),
      content,
    ];
    return Object.assign(groups, { index: span.start, input: source });
  }
}

export function startsWithWideCodeSpan(source: string): boolean {
  const line = source.trimStart();
  if (!line.startsWith('```')) return false;
  const span = codeSpans(line).next().value;
  // A fenced block cannot have backticks in its opening info string. Keep
  // the legacy same-line block syntax when a wide inline fence is unnecessary.
  return !!span && span.start === 0 && span.content.includes('``');
}

export const MARKDOWN_CODE_BLOCK: MultilineElementTransformer = {
  ...CODE,
  handleImportAfterStartMatch: (context) =>
    startsWithWideCodeSpan(context.lines[context.startLineIndex])
      ? null
      : CODE.handleImportAfterStartMatch?.(context),
};

export function $isInlineCode(node: LexicalNode | null): boolean {
  return $isTextNode(node) && node.hasFormat('code');
}

export function $isStyledInlineCode(node: LexicalNode | null): boolean {
  return (
    $isTextNode(node) &&
    $isInlineCode(node) &&
    (node.getFormat() !== IS_CODE || node.getStyle() !== '')
  );
}

function fenceCode(text: string): string {
  let size = 1;
  for (const [ticks] of text.matchAll(BACKTICKS)) {
    size = Math.max(size, ticks.length + 1);
  }
  const fence = '`'.repeat(size);
  const padding =
    text.startsWith('`') ||
    text.endsWith('`') ||
    (text.startsWith(' ') && text.endsWith(' ') && /[^ ]/.test(text))
      ? ' '
      : '';
  return fence + padding + text + padding + fence;
}

const codeSpanRegExp = new CodeSpanRegExp(BACKTICKS.source);

export const NATIVE_INLINE_CODE: TextMatchTransformer = {
  dependencies: [],
  export: (node) => {
    if (!$isTextNode(node) || !$isInlineCode(node)) return null;
    const text = $readExportText(node);
    if (!text) return '';
    const previous = node.getPreviousSibling();
    if (
      $isTextNode(previous) &&
      $isInlineCode(previous) &&
      $readExportText(previous)
    ) {
      return '';
    }
    // One span for adjacent slices. Colors and format changes do not affect
    // its delimiters or cause the payload to be escaped by the text formatter.
    const parts = [text];
    let next = node.getNextSibling();
    while ($isTextNode(next) && $isInlineCode(next)) {
      const content = $readExportText(next);
      if (!content) break;
      parts.push(content);
      next = next.getNextSibling();
    }
    return fenceCode(parts.join(''));
  },
  importRegExp: codeSpanRegExp,
  regExp: codeSpanRegExp,
  replace: (node, [, content]) => {
    const code = $createTextNode(content).setFormat(node.getFormat());
    if (!code.hasFormat('code')) code.toggleFormat('code');
    node.replace(code);
  },
  trigger: '`',
  type: 'text-match',
};
