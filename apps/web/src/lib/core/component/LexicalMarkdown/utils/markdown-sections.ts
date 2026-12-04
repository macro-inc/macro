/**
 * Cut markdown into sections that import to the same nodes apart as they do
 * together, so a renderer can key each section by its source and re-render
 * only the sections that changed.
 *
 * Markdown here is read by Lexical's line-based importer with Macro's
 * transformers, not by a CommonMark parser, so blocks are found by the
 * importer's own rules:
 *
 * - Fenced code is what Lexical's CODE import reads as code
 *   ({@link codeFenceLines}): backtick fences at any indentation, a fence that
 *   closes on its own line being one line long.
 * - Multi-line elements (`<details>`, an HTML `<blockquote>`, a
 *   `<system_notification>`, a `$$` equation) and raw HTML that runs to an
 *   explicit end (comments, `<pre>`, `<script>`, `<style>`, `<textarea>`) are
 *   tracked by their opening and closing tags.
 *
 * A section starts at a heading or an opening code fence at column 0 that
 * follows a blank line outside all of those, and only once the section before
 * it holds a line that is not blank: a heading or fence there starts a new
 * top-level node whatever came before it.
 *
 * Text that grows at its end, such as a streamed reply, keeps every section
 * but the last unchanged from one version to the next.
 */

import { codeFenceLines } from '@macro-inc/lexical-core/transformers/transformers';

const HEADING = /^#{1,6}(?:[ \t]|$)/;
const FENCE_AT_COLUMN_ZERO = /^`{3,}/;

/** Tags whose element spans lines until its closing tag; may nest. */
const NESTING_TAGS: ReadonlyArray<RegExp> = [
  /<(\/?)details(?:\s[^>]*)?>/gi,
  /<(\/?)blockquote\b[^>]*>/gi,
  /<(\/?)system\\?_notification\b[^>]*>/gi,
];

/** Raw HTML that runs to an explicit end, blank lines included. */
const RAW_HTML: ReadonlyArray<readonly [RegExp, string]> = [
  [/^ {0,3}<!--/, '-->'],
  [/^ {0,3}<pre(?:[\s>]|$)/i, '</pre>'],
  [/^ {0,3}<script(?:[\s>]|$)/i, '</script>'],
  [/^ {0,3}<style(?:[\s>]|$)/i, '</style>'],
  [/^ {0,3}<textarea(?:[\s>]|$)/i, '</textarea>'],
];

/** How many `$$` a line holds. */
function mathDelimiters(line: string): number {
  return line.split('$$').length - 1;
}

/** `markdown` cut before each top-level heading or code fence. */
export function splitMarkdownSections(markdown: string): string[] {
  const lines = markdown.split('\n');
  const inCode = codeFenceLines(lines);
  const sections: string[] = [];
  const depths = NESTING_TAGS.map(() => 0);
  let start = 0;
  let sectionHasText = false;
  let blankBefore = false;
  let inMath = false;
  let rawEnd: string | undefined;

  for (let index = 0; index < lines.length; index++) {
    const line = lines[index];
    const code = inCode[index];
    const opensCode = code && (index === 0 || !inCode[index - 1]);
    const atTopLevel =
      !inMath &&
      rawEnd === undefined &&
      depths.every((depth) => depth === 0) &&
      (index === 0 || !inCode[index - 1]);

    if (
      sectionHasText &&
      blankBefore &&
      atTopLevel &&
      ((!code && HEADING.test(line)) ||
        (opensCode && FENCE_AT_COLUMN_ZERO.test(line)))
    ) {
      sections.push(lines.slice(start, index).join('\n'));
      start = index;
      sectionHasText = false;
    }

    if (!code) {
      if (rawEnd !== undefined) {
        if (line.toLowerCase().includes(rawEnd)) rawEnd = undefined;
      } else {
        const raw = RAW_HTML.find(([open]) => open.test(line));
        if (raw && !line.toLowerCase().includes(raw[1])) rawEnd = raw[1];
      }
      NESTING_TAGS.forEach((tag, tagIndex) => {
        for (const match of line.matchAll(tag)) {
          depths[tagIndex] = Math.max(
            0,
            depths[tagIndex] + (match[1] === '/' ? -1 : 1)
          );
        }
      });
      // An odd count of `$$` opens or closes an equation spanning lines.
      if (mathDelimiters(line) % 2 === 1) inMath = !inMath;
    }

    const blank = line.trim() === '';
    if (!blank) sectionHasText = true;
    blankBefore = blank && !code;
  }
  sections.push(lines.slice(start).join('\n'));
  return sections;
}
