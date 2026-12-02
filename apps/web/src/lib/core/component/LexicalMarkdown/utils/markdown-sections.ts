/**
 * Cut markdown into sections that parse to the same blocks apart as they do
 * together, so a renderer can key each section by its source and re-render
 * only the sections that changed.
 *
 * A section starts at a top-level ATX heading or code fence that follows a
 * blank line. Either interrupts a paragraph, list or quote, and at column 0
 * after a blank line it can only be a new top-level block, so nothing before
 * it changes how it parses. No cut is made inside a code fence, a `$$` math
 * block, or an HTML block that runs to an explicit end (comments, `<pre>`,
 * `<script>`, `<style>`, `<textarea>`).
 *
 * Text that grows at its end, such as a streamed reply, keeps every section
 * but the last unchanged from one version to the next.
 */

const HEADING = /^#{1,6}(?:[ \t]|$)/;
const FENCE = /^ {0,3}(`{3,}|~{3,})/;
const MATH = /^ {0,3}\$\$/;
const RAW_HTML: ReadonlyArray<readonly [RegExp, string]> = [
  [/^ {0,3}<!--/, '-->'],
  [/^ {0,3}<pre(?:[\s>]|$)/i, '</pre>'],
  [/^ {0,3}<script(?:[\s>]|$)/i, '</script>'],
  [/^ {0,3}<style(?:[\s>]|$)/i, '</style>'],
  [/^ {0,3}<textarea(?:[\s>]|$)/i, '</textarea>'],
];

type Open =
  | { kind: 'fence'; marker: string }
  | { kind: 'math' }
  | { kind: 'html'; end: string };

/** What `line` opens, or nothing when it opens no multi-line block. */
function opens(line: string): Open | undefined {
  const fence = FENCE.exec(line);
  if (fence) return { kind: 'fence', marker: fence[1] };
  if (MATH.test(line) && !line.trim().slice(2).includes('$$')) {
    return { kind: 'math' };
  }
  for (const [start, end] of RAW_HTML) {
    if (start.test(line) && !line.toLowerCase().includes(end)) {
      return { kind: 'html', end };
    }
  }
  return undefined;
}

/** Whether `line` ends the block `open` started. */
function closes(open: Open, line: string): boolean {
  if (open.kind === 'fence') {
    const fence = FENCE.exec(line);
    return (
      fence !== null &&
      fence[1][0] === open.marker[0] &&
      fence[1].length >= open.marker.length &&
      line.slice(fence[0].length).trim() === ''
    );
  }
  if (open.kind === 'math') return MATH.test(line);
  return line.toLowerCase().includes(open.end);
}

/** `markdown` cut before each top-level heading or code fence. */
export function splitMarkdownSections(markdown: string): string[] {
  const lines = markdown.split('\n');
  const sections: string[] = [];
  let start = 0;
  let open: Open | undefined;
  let blankBefore = false;
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index];
    if (open) {
      if (closes(open, line)) open = undefined;
      blankBefore = false;
      continue;
    }
    if (
      index > start &&
      blankBefore &&
      (HEADING.test(line) || FENCE.test(line))
    ) {
      sections.push(lines.slice(start, index).join('\n'));
      start = index;
    }
    open = opens(line);
    blankBefore = line.trim() === '';
  }
  sections.push(lines.slice(start).join('\n'));
  return sections;
}
