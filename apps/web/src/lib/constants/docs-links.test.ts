import { existsSync, readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

const WEB_SOURCE = path.resolve(import.meta.dirname, '../..');
const DOCS = path.resolve(import.meta.dirname, '../../../../docs');

/** Every docs link the app's source writes: `${DOCS_BASE}/page#heading` or the
 * full `https://docs.macro.com/page#heading`. */
function appDocsLinks(): { file: string; page: string; heading?: string }[] {
  const links: { file: string; page: string; heading?: string }[] = [];
  const link =
    /(?:\$\{DOCS_BASE\}|https:\/\/docs\.macro\.com)\/([\w/-]+)(?:#([\w-]+))?/g;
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

/** The heading ids a docs page gets, as the site's build
 * (`apps/marketing/scripts/documentation.ts`) writes them. */
function headingIds(mdx: string): Set<string> {
  const ids = new Set<string>();
  const counts = new Map<string, number>();
  let fenced = false;
  for (const line of mdx.split('\n')) {
    if (line.startsWith('```')) fenced = !fenced;
    const heading = fenced ? undefined : /^#{1,6}\s+(.*)$/.exec(line)?.[1];
    if (heading === undefined) continue;
    const text = heading
      .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
      .replace(/[`*]/g, '');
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
    const missing = links.flatMap(({ file, page, heading }) => {
      const source = path.join(DOCS, `${page}.mdx`);
      if (!existsSync(source)) return [`${file}: no apps/docs/${page}.mdx`];
      const mdx = readFileSync(source, 'utf8');
      if (heading && !headingIds(mdx).has(heading))
        return [`${file}: apps/docs/${page}.mdx has no #${heading} heading`];
      return [];
    });
    expect(missing, missing.join('\n')).toEqual([]);
  });
});
