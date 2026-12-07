import {
  CODE,
  type MultilineElementTransformer,
  type TextMatchTransformer,
} from '@lexical/markdown';
import {
  $createTextNode,
  $isTextNode,
  IS_BOLD,
  IS_CODE,
  IS_ITALIC,
  IS_STRIKETHROUGH,
  type LexicalNode,
  type TextFormatType,
  type TextNode,
} from 'lexical';
import { DEFAULT_HIGHLIGHT_COLOR, readTextStyleColors } from '../textStyle';
import {
  $readExportText,
  getMarkdownExportScope,
} from './markdownExportSelection';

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

export function maskInlineCode(source: string, fill = 'x'): string {
  if (!source.includes('`')) return source;
  const parts = [];
  let offset = 0;
  for (const { start, end } of codeSpans(source)) {
    parts.push(source.slice(offset, start), fill.repeat(end - start));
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
    const { start, end, format, inner, trailing } = codeSpanEmphasis(
      source,
      span
    );
    const groups: [string, string, string, string, string] = [
      source.slice(start, end),
      inner ?? content,
      String(format),
      inner === undefined ? 'code' : 'emphasis',
      trailing ?? '',
    ];
    return Object.assign(groups, { index: start, input: source });
  }
}

const NATIVE_CODE_FORMATS = IS_CODE | IS_BOLD | IS_ITALIC | IS_STRIKETHROUGH;
const NATIVE_EMPHASIS = /\*+|_+|~+/g;
const PUNCTUATION = /[\p{P}\p{S}]/u;
const WHITESPACE = /\s/u;
type EmphasisDelimiter = {
  end: number;
  size: number;
  offset: number;
  char: string;
  canOpen: boolean;
  canClose: boolean;
};

function codeSpanEmphasis(
  source: string,
  { start, end, content }: { start: number; end: number; content: string }
): {
  start: number;
  end: number;
  format: number;
  inner?: string;
  trailing?: string;
} {
  const span = { start, end, format: 0 };
  if (!/[*_~]/.test(content)) return span;

  // Lexical only masks code spans that use its built-in text format
  // transformer. Mask the payload before resolving any native emphasis that
  // encloses this span, then let Lexical parse the unwrapped source again.
  const masked = maskInlineCode(source, '`');
  const openers: EmphasisDelimiter[] = [];
  let outer:
    | {
        start: number;
        end: number;
        format: number;
        inner?: string;
        trailing?: string;
      }
    | undefined;
  for (const run of masked.matchAll(NATIVE_EMPHASIS)) {
    const char = run[0][0];
    const first = run.index + Number(isEscaped(masked, run.index));
    const last = run.index + run[0].length;
    if (first === last) continue;
    const left = masked[first - 1];
    const right = masked[last];
    const leftFlanking = isEmphasisFlanking(right, left);
    const rightFlanking = isEmphasisFlanking(left, right);
    const closer: EmphasisDelimiter = {
      end: last,
      size: last - first,
      offset: first,
      char,
      canOpen:
        leftFlanking &&
        (char !== '_' || !rightFlanking || PUNCTUATION.test(left ?? '')),
      canClose:
        rightFlanking &&
        (char !== '_' || !leftFlanking || PUNCTUATION.test(right ?? '')),
    };
    let search = openers.length - 1;
    while (closer.canClose && closer.offset < closer.end && search >= 0) {
      const opener = openers[search];
      const length = Math.min(
        opener.end - opener.offset,
        closer.end - closer.offset
      );
      const blocked =
        (opener.canClose || closer.canOpen) &&
        (opener.size + closer.size) % 3 === 0 &&
        opener.size % 3 !== 0 &&
        closer.size % 3 !== 0;
      const used = char === '~' ? (length >= 2 ? 2 : 0) : Math.min(length, 3);
      if (opener.char !== char || blocked || used === 0) {
        search--;
        continue;
      }
      const opening = opener.end - used;
      const closing = closer.offset + used;
      if (
        opener.end <= start &&
        closer.offset >= end &&
        (!outer || opening < outer.start)
      ) {
        const format =
          char === '~'
            ? IS_STRIKETHROUGH
            : [0, IS_ITALIC, IS_BOLD, IS_BOLD | IS_ITALIC][used];
        outer = {
          start: opening,
          end: closing,
          format,
          inner:
            opener.end === start && closer.offset === end
              ? undefined
              : source.slice(opener.end, closer.offset),
        };
      }
      if (
        outer &&
        outer.inner === undefined &&
        opening === outer.end &&
        source[opening] === source[opening - 1]
      ) {
        // A delimiter run can close the code's emphasis and open a different
        // mark on the next segment. Consume both parts of that run together.
        outer.trailing =
          (outer.trailing ?? '') + source.slice(opening, closing);
        outer.end = closing;
      }
      opener.end = opening;
      closer.offset = closing;
      openers.length = search + Number(opening > opener.offset);
      search = openers.length - 1;
    }
    if (closer.canOpen && closer.offset < closer.end) openers.push(closer);
  }
  if (outer?.trailing && /^[ \t]+$/.test(source.slice(outer.end))) {
    outer.trailing += source.slice(outer.end);
    outer.end = source.length;
  }
  return outer ?? span;
}

function isEmphasisFlanking(
  inner: string | undefined,
  outer: string | undefined
): boolean {
  return (
    !!inner &&
    !WHITESPACE.test(inner) &&
    (!PUNCTUATION.test(inner) ||
      !outer ||
      WHITESPACE.test(outer) ||
      PUNCTUATION.test(outer))
  );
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

export function $dropsCodeStyle(node: TextNode): boolean {
  return (
    (node.getFormat() & ~NATIVE_CODE_FORMATS) !== 0 || node.getStyle() !== ''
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

function nativeCodeBytes(text: string): string {
  const [, leading, content, trailing] = /^(\s*)(.*?)(\s*)$/s.exec(text)!;
  return `${leading}\`${content}\`${trailing}`;
}

type ExportScope = NonNullable<ReturnType<typeof getMarkdownExportScope>>;

const highlightBoundaries = new WeakMap<ExportScope, Map<string, boolean>>();

export function $isolateStyledTextAtCodeBoundary(
  node: LexicalNode | null
): boolean {
  const scope = getMarkdownExportScope();
  if (!scope || !$isStyledOrdinaryText(node)) return false;
  let decisions = highlightBoundaries.get(scope);
  if (!decisions) {
    decisions = new Map();
    highlightBoundaries.set(scope, decisions);
  }
  const cached = decisions.get(node.getKey());
  if (cached !== undefined) return cached;

  let left = node.getPreviousSibling();
  const run = [node];
  while ($isStyledOrdinaryText(left)) {
    run.push(left);
    left = left.getPreviousSibling();
  }
  let right = node.getNextSibling();
  while ($isStyledOrdinaryText(right)) {
    run.push(right);
    right = right.getNextSibling();
  }
  // The attributed tags give a highlighted span its own emphasis boundary.
  // Use that boundary when adjacent == delimiters or emphasis punctuation in
  // the code payload could otherwise overlap the highlight.
  const isolate =
    ($isInlineCode(left) || $isInlineCode(right)) &&
    ((run.length > 1 &&
      run.some((text) => text.hasFormat('bold') && text.hasFormat('italic'))) ||
      [left, right].some(
        (code) =>
          $isTextNode(code) &&
          code.hasFormat('code') &&
          /[*_~]/.test($readExportText(code))
      ));
  for (const text of run) {
    let attributed = false;
    if (isolate) {
      const { color, highlight } = readTextStyleColors(text);
      attributed = scope.external
        ? text.hasFormat('highlight')
        : color !== null ||
          (highlight !== null && highlight !== DEFAULT_HIGHLIGHT_COLOR) ||
          (run.length === 1 &&
            text.hasFormat('highlight') &&
            /^\s|\s$|&(?=#)/.test($readExportText(text)));
    }
    decisions.set(text.getKey(), attributed);
  }
  return decisions.get(node.getKey()) === true;
}

function $isStyledOrdinaryText(node: LexicalNode | null): node is TextNode {
  return (
    $isTextNode(node) &&
    !node.hasFormat('code') &&
    (node.hasFormat('highlight') || node.getStyle() !== '')
  );
}

type CodeGroup = {
  first: TextNode;
  last: TextNode;
  text: string;
};

const exportGroups = new WeakMap<ExportScope, Map<string, CodeGroup | null>>();

function $codeGroup(node: TextNode): CodeGroup | null {
  const scope = getMarkdownExportScope();
  let groups = scope ? exportGroups.get(scope) : undefined;
  if (!groups && scope) {
    groups = new Map();
    exportGroups.set(scope, groups);
  }
  const existing = groups?.get(node.getKey());
  if (existing !== undefined) return existing;

  let first = node;
  let previous = first.getPreviousSibling();
  while ($isTextNode(previous) && previous.hasFormat('code')) {
    first = previous;
    previous = first.getPreviousSibling();
  }
  const run: TextNode[] = [];
  let current: LexicalNode | null = first;
  while ($isTextNode(current) && current.hasFormat('code')) {
    if ($readExportText(current)) run.push(current);
    current = current.getNextSibling();
  }
  if (!run.some($dropsCodeStyle)) {
    for (const code of run) groups?.set(code.getKey(), null);
    return null;
  }

  let result: CodeGroup | null = null;
  for (let start = 0; start < run.length; ) {
    const formats = run[start].getFormat() & NATIVE_CODE_FORMATS;
    let end = start + 1;
    while (
      end < run.length &&
      (run[end].getFormat() & NATIVE_CODE_FORMATS) === formats
    ) {
      end++;
    }
    const group = run.slice(start, end);
    const entry: CodeGroup = {
      first: group[0],
      last: group[group.length - 1],
      text: group.map($readExportText).join(''),
    };
    for (const code of group) {
      groups?.set(code.getKey(), entry);
      if (code.is(node)) result = entry;
    }
    start = end;
  }
  return result;
}

export function codeFormatView(node: LexicalNode | null) {
  if (!$isTextNode(node) || !node.hasFormat('code')) return node;
  return new Proxy(node, {
    get(target, key, receiver) {
      if (key === 'hasFormat') {
        return (format: TextFormatType) =>
          format !== 'highlight' && node.hasFormat(format);
      }
      return Reflect.get(target, key, receiver);
    },
  });
}

function previousCodeNeighbor(node: LexicalNode | null, grouped: boolean) {
  if ($isolateStyledTextAtCodeBoundary(node)) return null;
  if (
    !$isTextNode(node) ||
    node.hasFormat('code') ||
    !(grouped || node.hasFormat('highlight') || node.getStyle()) ||
    !/^\s+$/.test($readExportText(node))
  ) {
    return codeFormatView(node);
  }
  // Styled text next to this span exports whitespace as character references.
  // The native formatter must see that the previous node opened its marks.
  return new Proxy(node, {
    get(target, key, receiver) {
      if (key === 'getTextContent') return () => '&#32;';
      return Reflect.get(target, key, receiver);
    },
  });
}

const codeSpanRegExp = new CodeSpanRegExp(BACKTICKS.source);

export const NATIVE_INLINE_CODE: TextMatchTransformer = {
  dependencies: [],
  export: (node, _exportChildren, exportFormat) => {
    if (!$isTextNode(node) || !$isInlineCode(node)) return null;
    const text = $readExportText(node);
    if (!text) return '';
    const group = $codeGroup(node);
    if (group && !group.first.is(node)) return '';
    const first = group?.first ?? node;
    const last = group?.last ?? node;
    const content = group ? fenceCode(group.text) : nativeCodeBytes(text);
    const view = new Proxy(node, {
      get(target, key, receiver) {
        if (key === 'hasFormat') {
          return (format: TextFormatType) =>
            format !== 'highlight' && node.hasFormat(format);
        }
        if (key === 'getPreviousSibling') {
          return () =>
            previousCodeNeighbor(first.getPreviousSibling(), !!group);
        }
        if (key === 'getNextSibling') {
          return () => {
            const next = last.getNextSibling();
            return $isolateStyledTextAtCodeBoundary(next)
              ? null
              : codeFormatView(next);
          };
        }
        if (key === 'isSelected') return () => false;
        if (key === 'getTextContent') return () => content;
        return Reflect.get(target, key, receiver);
      },
    });
    return exportFormat(view, content);
  },
  importRegExp: codeSpanRegExp,
  regExp: codeSpanRegExp,
  getEndIndex: (node, match) => {
    const end = (match.index ?? 0) + match[0].length;
    // At end of input a native emphasis match can tie a code span whose
    // closing delimiter also opens the next mark. Prefer the code match.
    // TextNode.splitText clamps the end offset to the available text.
    return match[4] && end === node.getTextContentSize() ? end + 1 : end;
  },
  replace: (node, [, content, format, kind, trailing]) => {
    const emphasis = node.getFormat() | Number(format ?? 0);
    if (kind === 'emphasis') {
      return node.setTextContent(content).setFormat(emphasis);
    }
    const tail = trailing
      ? $createTextNode(trailing)
          .setFormat(node.getFormat())
          .setStyle(node.getStyle())
      : undefined;
    if (tail) node.insertAfter(tail);
    node.replace($createTextNode(content).setFormat(emphasis | IS_CODE));
    return tail;
  },
  trigger: '`',
  type: 'text-match',
};
