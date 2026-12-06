import { MAX_BATCH_CHARACTERS } from './segments';
export type FormatTag = 'b' | 'strong' | 'i' | 'em' | 's' | 'u';
export type InlineSpan =
  | { type: 'text'; text: string }
  | { type: 'format'; tag: FormatTag; children: InlineSpan[] }
  | { type: 'key'; key: string; atom: boolean; children: InlineSpan[] };
export type TranslationBlock = { key: string; html: string };
export type ExclusionRule<T> = {
  id: string;
  match: (node: T) => boolean;
  mode: 'skip' | 'atom';
};
export type ExclusionCounts = Record<string, { skip: number; atom: number }>;

const FORMATS = new Set<string>(['b', 'strong', 'i', 'em', 's', 'u']);
export function isFormatTag(tag: string): tag is FormatTag {
  return FORMATS.has(tag);
}
export function escapeText(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}
export function spanHtml(span: InlineSpan): string {
  if (span.type === 'text') return escapeText(span.text);
  if (span.type === 'format')
    return `<${span.tag}>${span.children.map(spanHtml).join('')}</${span.tag}>`;
  return span.atom
    ? `<span k="${span.key}" translate="no"></span>`
    : `<a k="${span.key}">${span.children.map(spanHtml).join('')}</a>`;
}
export function blockHtml(key: string, spans: InlineSpan[]): string {
  return `<p k="${key}">${spans.map(spanHtml).join('')}</p>`;
}
export function countExclusion(
  counts: ExclusionCounts,
  id: string,
  mode: 'skip' | 'atom'
) {
  counts[id] ??= { skip: 0, atom: 0 };
  const count = counts[id];
  count[mode] += 1;
}

/** Parse only inert text and whitelisted spans, never nodes used by the live renderer. */
export function readBlock(
  html: string,
  original: TranslationBlock
): InlineSpan[] | undefined {
  const parser = new DOMParser();
  const source = parser.parseFromString(original.html, 'text/html').body
    .firstElementChild;
  const body = parser.parseFromString(html, 'text/html').body;
  const root = body.firstElementChild;
  if (
    !source ||
    !root ||
    root.tagName !== 'P' ||
    root.getAttribute('k') !== original.key ||
    body.children.length !== 1 ||
    [...body.childNodes].some(
      (node) => node !== root && node.textContent?.trim()
    )
  )
    return;
  const expected = new Map<string, { atom: boolean; links: string[] }>();
  for (const element of source.querySelectorAll('[k]')) {
    const key = element.getAttribute('k');
    if (!key) return;
    const links: string[] = [];
    for (
      let parent = element.parentElement;
      parent && parent !== source;
      parent = parent.parentElement
    ) {
      if (parent.tagName === 'A') links.unshift(parent.getAttribute('k') ?? '');
    }
    expected.set(key, { atom: element.tagName !== 'A', links });
  }
  const seen = new Set<string>();
  let valid = true;
  const visit = (node: Node, links: string[]): InlineSpan[] => {
    if (node.nodeType === Node.TEXT_NODE)
      return [{ type: 'text', text: node.textContent ?? '' }];
    if (!(node instanceof Element)) return [];
    const key = node.getAttribute('k');
    if (key) {
      const entry = expected.get(key);
      if (
        !entry ||
        seen.has(key) ||
        entry.links.join('/') !== links.join('/')
      ) {
        valid = false;
        return [];
      }
      seen.add(key);
      if (entry.atom) {
        if (node.textContent || node.children.length) valid = false;
        return [{ type: 'key', key, atom: true, children: [] }];
      }
      return [
        {
          type: 'key',
          key,
          atom: false,
          children: [...node.childNodes].flatMap((child) =>
            visit(child, [...links, key])
          ),
        },
      ];
    }
    const tag = node.tagName.toLowerCase();
    if (!isFormatTag(tag)) {
      if (node.querySelector('[k]')) valid = false;
      return [{ type: 'text', text: node.textContent ?? '' }];
    }
    return [
      {
        type: 'format',
        tag,
        children: [...node.childNodes].flatMap((child) => visit(child, links)),
      },
    ];
  };
  const spans = [...root.childNodes].flatMap((node) => visit(node, []));
  if (
    !valid ||
    seen.size !== expected.size ||
    (/\p{L}/u.test(source.textContent ?? '') &&
      !/\p{L}/u.test(root.textContent ?? ''))
  )
    return;
  // Keep separators between split blocks even when the model trims its reply.
  const sourceText = source.textContent ?? '';
  const translatedText = root.textContent ?? '';
  const leading = sourceText.match(/^\s+/u)?.[0];
  const trailing = sourceText.match(/\s+$/u)?.[0];
  if (leading && !/^\s/u.test(translatedText))
    spans.unshift({ type: 'text', text: leading });
  if (trailing && !/\s$/u.test(translatedText))
    spans.push({ type: 'text', text: trailing });
  return spans;
}

/** Cut at spaces; only overlong words need a surrogate-safe hard cut. */
function* chunkSpans(
  spans: InlineSpan[],
  fits: (spans: InlineSpan[]) => boolean
): Generator<InlineSpan[]> {
  type Wrapper = Exclude<InlineSpan, { type: 'text' }>;
  type Unit = { span: InlineSpan; path: Wrapper[] };
  const units: Unit[] = [];
  const visit = (span: InlineSpan, path: Wrapper[]) => {
    if (span.type === 'text') {
      for (const text of span.text.match(/[^ ]+ *| +/gu) ?? [])
        units.push({ span: { type: 'text', text }, path });
    } else if (span.type === 'key' && (span.atom || !span.children.length))
      units.push({ span, path });
    else {
      const duplicate =
        span.type === 'format' &&
        path.some(
          (parent) => parent.type === 'format' && parent.tag === span.tag
        );
      for (const child of span.children)
        visit(child, duplicate ? path : [...path, span]);
    }
  };
  spans.forEach((span) => visit(span, []));
  const build = (items: Unit[]): InlineSpan[] => {
    const result: InlineSpan[] = [];
    let previous: Wrapper[] = [];
    const parents: InlineSpan[][] = [result];
    for (const unit of items) {
      let common = 0;
      while (common < previous.length && previous[common] === unit.path[common])
        common += 1;
      parents.length = common + 1;
      for (const wrapper of unit.path.slice(common)) {
        const copy: Wrapper = { ...wrapper, children: [] };
        parents[parents.length - 1].push(copy);
        parents.push(copy.children);
      }
      parents[parents.length - 1].push(unit.span);
      previous = unit.path;
    }
    return result;
  };
  let pending: Unit[] = [];
  for (const unit of units) {
    if (pending.length && !fits(build([...pending, unit]))) {
      yield build(pending);
      pending = [];
    }
    if (unit.span.type !== 'text') {
      pending.push(unit);
      continue;
    }
    let text = unit.span.text;
    while (text && !fits(build([{ ...unit, span: { type: 'text', text } }]))) {
      let low = 0;
      let high = text.length;
      while (low < high) {
        const middle = Math.ceil((low + high) / 2);
        if (
          fits(
            build([
              { ...unit, span: { type: 'text', text: text.slice(0, middle) } },
            ])
          )
        )
          low = middle;
        else high = middle - 1;
      }
      if (/[\uD800-\uDBFF]/u.test(text[low - 1])) low -= 1;
      if (low === 0) break;
      yield build([
        { ...unit, span: { type: 'text', text: text.slice(0, low) } },
      ]);
      text = text.slice(low);
    }
    if (text) pending.push({ ...unit, span: { type: 'text', text } });
  }
  if (pending.length) yield build(pending);
}

/** Split occurrences get fresh keys, each mapped back to an original inline node. */
export function planBlocks(groups: InlineSpan[][]) {
  const blocks: TranslationBlock[] = [];
  const origins = new Map<string, string>();
  const parts: {
    block: TranslationBlock;
    group: number;
    requestIndex?: number;
  }[] = [];
  let next = 0;
  const remap = (spans: InlineSpan[]) => {
    let index = next;
    const entries = new Map<string, string>();
    const copy = (span: InlineSpan): InlineSpan => {
      if (span.type === 'text') return span;
      const children = span.children.map(copy);
      if (span.type === 'format') return { ...span, children };
      const key = `${span.atom ? 'a' : 'l'}${index++}`;
      entries.set(key, span.key);
      return { ...span, key, children };
    };
    return { spans: spans.map(copy), entries, next: index };
  };
  const fits = (spans: InlineSpan[]) =>
    JSON.stringify([blockHtml(`b${parts.length}`, remap(spans).spans)])
      .length <= MAX_BATCH_CHARACTERS;
  const plainText = (spans: InlineSpan[]): string =>
    spans
      .map((span) =>
        span.type === 'text' ? span.text : plainText(span.children)
      )
      .join('');
  groups.forEach((spans, group) => {
    for (const chunk of chunkSpans(spans, fits)) {
      const mapped = remap(chunk);
      next = mapped.next;
      for (const [key, original] of mapped.entries) origins.set(key, original);
      const key = `b${parts.length}`;
      const block = { key, html: blockHtml(key, mapped.spans) };
      const requestIndex =
        /\p{L}/u.test(plainText(chunk)) &&
        JSON.stringify([block.html]).length <= MAX_BATCH_CHARACTERS
          ? blocks.push(block) - 1
          : undefined;
      parts.push({ block, group, requestIndex });
    }
  });
  return { blocks, origins, parts };
}
