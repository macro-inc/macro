import { existsSync, readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

const WEB_SOURCE = path.resolve(import.meta.dirname, '../..');
const DOCS = path.resolve(import.meta.dirname, '../../../../docs');
const DOCS_SITE = 'https://macro.com/docs/';

type DocsLink = { file: string; page: string; heading?: string };

/** Every docs link the app's source writes: `${DOCS_BASE}/page#heading`, or
 * the full `https://docs.macro.com/page#heading` or
 * `https://macro.com/docs/page#heading`. */
function appDocsLinks(): DocsLink[] {
  const links: DocsLink[] = [];
  const link =
    /(?:\$\{DOCS_BASE\}|https:\/\/docs\.macro\.com|https:\/\/macro\.com\/docs)\/([\w/-]+)(?:#([\p{L}\p{N}_-]+))?/gu;
  const visit = (directory: string) => {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const file = path.join(directory, entry.name);
      if (entry.isDirectory()) {
        if (entry.name !== 'node_modules' && entry.name !== 'generated')
          visit(file);
        continue;
      }
      if (!/\.tsx?$/.test(entry.name) || /\.test\.tsx?$/.test(entry.name))
        continue;
      for (const [, page, heading] of readFileSync(file, 'utf8').matchAll(link))
        links.push({ file: path.relative(WEB_SOURCE, file), page, heading });
    }
  };
  visit(WEB_SOURCE);
  return links;
}

/** Where the site sends a docs path that `docs.json` redirects: another docs
 * page, or a URL off the docs. */
function redirectsByPath(): Map<string, string> {
  const config = JSON.parse(
    readFileSync(path.join(DOCS, 'docs.json'), 'utf8')
  ) as { redirects: { source: string; destination: string }[] };
  return new Map(
    config.redirects.map(({ source, destination }) => [source, destination])
  );
}

/** The heading ids a docs page gets, as the site's build
 * (`apps/marketing/scripts/documentation.ts`) writes them: the body after its
 * frontmatter, less an H1 that repeats the page title. */
function headingIds(mdx: string): Set<string> {
  const lines = mdx.split(/\r?\n/);
  let start = 0;
  let title: string | undefined;
  if (lines[0] === '---') {
    const end = lines.indexOf('---', 1);
    for (const line of lines.slice(1, end))
      title ??= /^title:\s*"?(.*?)"?\s*$/.exec(line)?.[1];
    start = end + 1;
  }

  const ids = new Set<string>();
  const counts = new Map<string, number>();
  // A fence closes on a run of its own character at least as long as the one
  // that opened it, with nothing after it.
  let fence: string | undefined;
  for (const line of lines.slice(start)) {
    const marker = /^\s{0,3}(`{3,}|~{3,})(.*)$/.exec(line);
    if (!fence && marker) {
      fence = marker[1];
      continue;
    }
    if (fence) {
      const closes =
        marker?.[1][0] === fence[0] &&
        marker[1].length >= fence.length &&
        !marker[2].trim();
      if (closes) fence = undefined;
      continue;
    }

    const heading = /^(?:>\s*)?\s{0,3}(#{1,6})\s+(.*?)(?:\s+#+)?\s*$/.exec(
      line
    );
    if (!heading) continue;
    const text = heading[2]
      .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
      .replace(/[`*]/g, '');
    if (heading[1] === '#' && text === title) continue;

    const base = text
      .toLowerCase()
      .replace(/[^\p{L}\p{N}_\s-]/gu, '')
      .replace(/\s/g, '-');
    const count = counts.get(base) ?? 0;
    counts.set(base, count + 1);
    ids.add(count ? `${base}-${count}` : base);
  }
  return ids;
}

/** Why the site can't open a link's page and heading, or nothing when it can. */
function missingTarget(
  { page, heading }: DocsLink,
  redirects: Map<string, string>
): string | undefined {
  const destination = redirects.get(`/${page}`);
  let served = page;
  if (destination?.startsWith(DOCS_SITE))
    served = destination.slice(DOCS_SITE.length);
  else if (destination !== undefined)
    return heading
      ? `/${page} redirects to ${destination}, which has no #${heading}`
      : undefined;

  const source = path.join(DOCS, `${served}.mdx`);
  if (!existsSync(source)) return `no apps/docs/${served}.mdx`;
  if (heading && !headingIds(readFileSync(source, 'utf8')).has(heading))
    return `apps/docs/${served}.mdx has no #${heading} heading`;
  return undefined;
}

describe('docs heading ids', () => {
  it('reads headings outside code fences, as the site builds them', () => {
    const mdx = [
      '---',
      'title: "Search"',
      '---',
      '# Search',
      '````md',
      '```',
      '## Inside the fence',
      '```js trailing text',
      '````',
      '> ### Café notes',
      '## Search operators ##',
      '~~~',
      '# Also inside',
      '~~~',
    ].join('\r\n');
    expect([...headingIds(mdx)]).toEqual(['café-notes', 'search-operators']);
  });
});

describe('docs links in the app', () => {
  const links = appDocsLinks();

  it('finds the links the Search view and Mail open', () => {
    expect(links).toContainEqual(
      expect.objectContaining({
        page: 'product/search',
        heading: 'search-operators',
      })
    );
    expect(links).toContainEqual(
      expect.objectContaining({
        page: 'product/search',
        heading: 'search-mail',
      })
    );
  });

  it('opens a page and a heading that exist in apps/docs', () => {
    const redirects = redirectsByPath();
    const missing = links.flatMap((link) => {
      const reason = missingTarget(link, redirects);
      return reason ? [`${link.file}: ${reason}`] : [];
    });
    expect(missing, missing.join('\n')).toEqual([]);
  });
});
