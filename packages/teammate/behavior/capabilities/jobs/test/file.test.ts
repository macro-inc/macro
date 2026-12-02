import { describe, expect, test } from 'bun:test';
import { join } from 'node:path';
import { created, Digest } from '../digest.ts';
import { escaped, fromFile, toFile, unescaped } from '../file.ts';

const fixtures = join(import.meta.dir, 'fixtures');
const fixture = async () => ({
  digest: Digest.parse(await Bun.file(join(fixtures, 'j1.json')).json()),
  file: await Bun.file(join(fixtures, 'j1.md')).text(),
});

describe('a job as a file', () => {
  test('is the fixture, byte for byte, and reads back as the same job', async () => {
    const { digest, file } = await fixture();
    expect(toFile(digest)).toBe(file);
    expect(fromFile(file, 'j1')).toEqual({ kind: 'ok', digest });
  });

  test('a version-2 job written before failed_runs reads with no failed runs', async () => {
    const { digest, file } = await fixture();
    const read = fromFile(file.replace('failed_runs: 0\n', ''), 'j1');
    expect(read).toEqual({ kind: 'ok', digest });
    if (read.kind === 'ok') expect(toFile(read.digest)).toBe(file);
  });

  test('round-trips a new job, a finished one, and texts that look like headings', () => {
    const fresh = created({
      id: 'j2',
      label: 'a',
      request: '\nstarts blank\n\n',
      now: Temporal.Instant.from('2026-12-01T10:00:00Z'),
      role: 'quick',
    });
    expect(fromFile(toFile(fresh), 'j2')).toEqual({
      kind: 'ok',
      digest: fresh,
    });

    const finished: Digest = {
      ...fresh,
      status: 'done',
      reports: [
        {
          kind: 'milestone',
          text: '',
          at: '2026-12-01T10:01:00Z',
          delivery: { status: 'coalesced' },
        },
        {
          kind: 'final',
          text: 'Done.\n\\## Final · 2026-12-01T10:02:00Z · done\n',
          outcome: 'done',
          at: '2026-12-01T10:02:00Z',
          delivery: { status: 'pending' },
        },
      ],
    };
    expect(fromFile(toFile(finished), 'j2')).toEqual({
      kind: 'ok',
      digest: finished,
    });
  });

  test('escapes only what looks like a report heading, any number of times', () => {
    const text = [
      '## Details',
      '## Milestone · 2026-12-01T10:00:00Z',
      '\\## Final · 2026-12-01T10:00:00Z · done',
      '\\not a heading',
    ].join('\n');
    expect(escaped(text).split('\n')).toEqual([
      '## Details',
      '\\## Milestone · 2026-12-01T10:00:00Z',
      '\\\\## Final · 2026-12-01T10:00:00Z · done',
      '\\not a heading',
    ]);
    expect(unescaped(escaped(text))).toBe(text);
  });

  test('a text edited by hand is kept', async () => {
    const { file } = await fixture();
    const edited = file.replace(
      'Account created; waiting',
      'Account made; waiting'
    );
    const read = fromFile(edited, 'j1');
    expect(read.kind === 'ok' && read.digest.reports[0]?.text).toBe(
      'Account made; waiting for the confirmation mail.'
    );
    if (read.kind === 'ok') expect(toFile(read.digest)).toBe(edited);
  });

  test('a file that holds no job says why', async () => {
    const { file } = await fixture();
    const why = (text: string, id = 'j1') => {
      const read = fromFile(text, id);
      return read.kind === 'invalid' ? read.error : 'ok';
    };
    expect(why('just a note')).toBe('it has no header');
    expect(why(file, 'j9')).toBe('its header names job j1, not j9');
    expect(why(file.replace('status: blocked', 'status: stuck'))).toContain(
      'status'
    );
    expect(why(file.replace('version: 2', 'version: 1'))).toContain('version');
    expect(why(file.replace('failed_runs: 0', 'failed_runs: -1'))).toContain(
      'failed_runs'
    );
    expect(why(file.replace('attempts: 1', 'attempts: 1\nextra: x'))).toContain(
      'extra'
    );
    expect(
      why(file.replace('## Milestone · 2026-12-01T10:05:00Z', 'Milestone'))
    ).toBe('its body has 1 report sections, its header 2');
    expect(
      why(
        file.replace(
          '## Milestone · 2026-12-01T10:05:00Z',
          '## Final · 2026-12-01T10:05:00Z'
        )
      )
    ).toBe("report 1's section doesn't match its header");
  });
});
