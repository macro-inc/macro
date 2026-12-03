import type { ResultError } from '@core/util/result';
import type { BaseFetchErrorCode } from '@core/util/safeFetch';
import { err, ok } from 'neverthrow';
import { describe, expect, it } from 'vitest';
import {
  type AgentMailFetch,
  AgentMailSnapshotError,
  createAgentMailSnapshotSource,
} from './agent-mail';

function failure(code: BaseFetchErrorCode): ResultError<BaseFetchErrorCode> {
  return Object.assign(new Error(code), { code });
}

describe('agent mail snapshot reads', () => {
  it('asks for the snapshot by id and reads its content', async () => {
    const paths: string[] = [];
    const fetchPath: AgentMailFetch = async (path) => {
      paths.push(path);
      return ok({
        subject: 'Invoice 1042',
        from: 'billing@vendor.example',
        to: ['agent@team.example'],
        date: '2026-12-02T15:04:00Z',
        excerpt: 'Attached.',
        attachmentCount: 0,
      });
    };

    const read = await createAgentMailSnapshotSource(fetchPath).read('a/b');

    expect(paths).toEqual(['/email/agent-mailbox/snapshots/a%2Fb']);
    expect(read.kind === 'loaded' && read.snapshot.subject).toBe(
      'Invoice 1042'
    );
  });

  it('answers not found, forbidden and a malformed body with nothing to show', async () => {
    for (const result of [
      err([failure('NOT_FOUND')]),
      err([failure('FORBIDDEN')]),
      ok({ subject: 'only a subject' }),
    ]) {
      const source = createAgentMailSnapshotSource(async () => result);
      expect(await source.read('snapshot-1')).toEqual({ kind: 'unavailable' });
    }
  });

  it('throws any other failure, so the card can offer a retry', async () => {
    const source = createAgentMailSnapshotSource(async () =>
      err([failure('SERVER_ERROR')])
    );
    await expect(source.read('snapshot-1')).rejects.toBeInstanceOf(
      AgentMailSnapshotError
    );
  });
});
