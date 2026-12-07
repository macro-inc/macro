import { describe, expect, test } from 'bun:test';
import { z } from 'zod';
import { readFrontmatter, writeFrontmatter } from '../frontmatter.ts';

const Entry = z.object({
  id: z.string(),
  title: z.string(),
  tags: z.array(z.string()),
  updated: z.string(),
  note: z.string().optional(),
});

describe('frontmatter', () => {
  test("an empty list is always written on its key's line, nested or not, and reads back empty", () => {
    const Lists = z.object({
      id: z.string(),
      tags: z.array(z.string()),
      run: z.object({ steps: z.array(z.string()) }),
    });
    const text = writeFrontmatter(
      { id: 'e1', tags: [], run: { steps: [] } },
      Lists,
      'body'
    );
    expect(text).toBe(
      ['---', 'id: e1', 'tags: []', 'run:', '  steps: []', '---', 'body'].join(
        '\n'
      )
    );
    const read = readFrontmatter(text, Lists);
    expect(read.kind === 'ok' && read.data).toEqual({
      id: 'e1',
      tags: [],
      run: { steps: [] },
    });
  });

  test('writes the header in the schema order, lists as lists, and the body byte for byte', () => {
    const body = '# Notes\r\n\n---\nnot a fence for the header\n  trailing  \n';
    const text = writeFrontmatter(
      {
        updated: '2026-12-01T10:00:00Z',
        tags: ['people', 'a: b'],
        title: 'Who: Wolf # owner',
        id: 'e1',
        note: undefined,
      },
      Entry,
      body
    );
    expect(text).toBe(
      [
        '---',
        'id: e1',
        'title: "Who: Wolf # owner"',
        'tags:',
        '  - people',
        '  - "a: b"',
        'updated: 2026-12-01T10:00:00Z',
        '---',
        body,
      ].join('\n')
    );
    const read = readFrontmatter(text, Entry);
    expect(read).toEqual({
      kind: 'ok',
      data: {
        id: 'e1',
        title: 'Who: Wolf # owner',
        tags: ['people', 'a: b'],
        updated: '2026-12-01T10:00:00Z',
      },
      body,
    });
  });

  test('a file with no header is none, with its whole text as the body', () => {
    expect(readFrontmatter('just notes\n---\n', Entry)).toEqual({
      kind: 'none',
      body: 'just notes\n---\n',
    });
  });

  test('a header that is not YAML, does not fit, or never closes is invalid, with why', () => {
    const broken = readFrontmatter('---\nid: [\n---\nbody', Entry);
    expect(broken.kind).toBe('invalid');
    if (broken.kind === 'invalid')
      expect(broken.error).toStartWith("the header isn't YAML");

    const unfit = readFrontmatter('---\nid: e1\ntags: x\n---\n', Entry);
    expect(unfit.kind).toBe('invalid');
    if (unfit.kind === 'invalid') {
      expect(unfit.error).toContain('title');
      expect(unfit.error).toContain('tags');
    }

    expect(readFrontmatter('---\nid: e1\n', Entry)).toEqual({
      kind: 'invalid',
      error: "the header's closing --- is missing",
    });
  });

  test('reads a Windows file and an empty header', () => {
    const read = readFrontmatter(
      '---\r\nid: e1\r\ntitle: t\r\ntags: []\r\nupdated: u\r\n---\r\nbody\r\n',
      Entry
    );
    expect(read).toEqual({
      kind: 'ok',
      data: { id: 'e1', title: 't', tags: [], updated: 'u' },
      body: 'body\r\n',
    });
    expect(readFrontmatter('---\n---\nbody', z.object({}).strict())).toEqual({
      kind: 'ok',
      data: {},
      body: 'body',
    });
  });

  test('refuses to write what does not fit', () => {
    expect(() =>
      writeFrontmatter(
        { id: 'e1', title: 't', tags: [], updated: 'u' },
        Entry.extend({ title: z.string().min(5) }),
        ''
      )
    ).toThrow();
  });
});
