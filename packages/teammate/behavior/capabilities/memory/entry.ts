/**
 * One memory as a markdown file. Entries this capability writes start with a
 * small header (`---`, `key: value` lines, `---`); any other markdown in an
 * area, such as the charter's `notes.md`, is still read, as an entry whose id
 * is its file name, but it is never rewritten or deleted here.
 */
import type { Scope } from './config.ts';

export type Entry = {
  readonly scope: Scope;
  readonly id: string;
  readonly title: string;
  readonly tags: readonly string[];
  /** When it was last written (ISO instant). */
  readonly updated: string;
  readonly body: string;
  /** Written by `remember`: the only kind `remember` replaces and `forget` removes. */
  readonly managed: boolean;
};

export const extension = '.md';
const fence = '---';
const idPattern = /^[a-z0-9][a-z0-9_-]{0,63}$/;

export const isId = (id: string): boolean => idPattern.test(id);

/** A file-safe id from words; undefined if nothing is left. */
export const slug = (words: string): string | undefined => {
  const id = words
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 64)
    .replace(/-+$/g, '');
  return id === '' ? undefined : id;
};

const oneLine = (text: string): string => text.replace(/\s+/g, ' ').trim();

export const render = (entry: Omit<Entry, 'managed' | 'scope'>): string =>
  [
    fence,
    `id: ${entry.id}`,
    `title: ${oneLine(entry.title)}`,
    `tags: ${entry.tags.map(oneLine).join(', ')}`,
    `updated: ${entry.updated}`,
    fence,
    '',
    `${entry.body.trim()}\n`,
  ].join('\n');

const heading = /^#\s+(.+)$/m;

/** The entry in a file called `<stem>.md`; `modified` stands in for `updated` when the file has no header. */
export const parse = (
  scope: Scope,
  stem: string,
  text: string,
  modified: string
): Entry => {
  if (text.startsWith(`${fence}\n`)) {
    const end = text.indexOf(`\n${fence}\n`, fence.length);
    if (end !== -1) {
      const fields = new Map<string, string>();
      for (const line of text.slice(fence.length + 1, end).split('\n')) {
        const colon = line.indexOf(': ');
        if (colon > 0) fields.set(line.slice(0, colon), line.slice(colon + 2));
        else if (line.endsWith(':')) fields.set(line.slice(0, -1), '');
      }
      return {
        scope,
        id: stem,
        title: fields.get('title') || stem,
        tags: (fields.get('tags') ?? '')
          .split(',')
          .map((tag) => tag.trim())
          .filter((tag) => tag !== ''),
        updated: fields.get('updated') || modified,
        body: text.slice(end + fence.length + 2).trim(),
        managed: true,
      };
    }
  }
  return {
    scope,
    id: stem,
    title: heading.exec(text)?.[1]?.trim() || stem,
    tags: [],
    updated: modified,
    body: text.trim(),
    managed: false,
  };
};
