import { createRoot } from 'solid-js';
import { expect, it, vi } from 'vitest';
import type { MailboxRemovalSource } from '../context/crm-sources';
import type {
  DeletionDone,
  DeletionPreview,
  RemovalResult,
} from '../core/mailbox-removal';
import { createDeletionPrompt, leaveDeletion } from './record-deletion';

type DeletionSource = Pick<
  MailboxRemovalSource,
  'previewDeletion' | 'deleteRecords'
>;

const COMPANY = { type: 'company' as const, id: 'company-1' };
const TARGET = { records: [COMPANY], name: 'Acme' };
const PREVIEW: DeletionPreview = {
  records: [COMPANY],
  companies: 1,
  contacts: 2,
  pipelines: 3,
  discussions: 1,
  domains: ['acme.example'],
  syncedCompanies: 1,
  revision: 'r1',
};
const DONE: DeletionDone = {
  removalId: 'removal-1',
  companies: 1,
  contacts: 2,
  deleted: { companies: ['company-1'], contacts: ['contact-1', 'contact-2'] },
  refresh: () => {},
};

const counted = (
  preview: Partial<DeletionPreview> = {}
): RemovalResult<DeletionPreview> => ({
  ok: true,
  value: { ...PREVIEW, ...preview },
});

function prompt(source: DeletionSource) {
  const heard = { deleted: vi.fn(), failed: vi.fn() };
  const created = createRoot(() => createDeletionPrompt(source, heard));
  return { prompt: created, heard };
}

it('deletes exactly what it counted, blocking mail from a company mail sync added', async () => {
  const source = {
    previewDeletion: vi.fn(async () => counted()),
    deleteRecords: vi.fn(
      async (): Promise<RemovalResult<DeletionDone>> => ({
        ok: true,
        value: DONE,
      })
    ),
  };
  const { prompt: deletion, heard } = prompt(source);

  await deletion.offer(TARGET);
  expect(deletion.state.phase).toBe('confirm');
  expect(deletion.state.preview).toEqual(PREVIEW);
  expect(deletion.state.block).toBe(true);
  expect(source.previewDeletion).toHaveBeenCalledWith([COMPANY]);

  expect(await deletion.confirm()).toBe(true);
  expect(source.deleteRecords).toHaveBeenCalledWith({
    preview: PREVIEW,
    blockDomains: true,
    requestKey: expect.any(String),
  });
  expect(heard.deleted).toHaveBeenCalledWith(DONE);
  expect(deletion.state.phase).toBe('closed');
});

it('leaves mail unblocked by default for records a person added, and never blocks without a domain', async () => {
  const deleteRecords = vi.fn(
    async (): Promise<RemovalResult<DeletionDone>> => ({
      ok: true,
      value: DONE,
    })
  );
  const { prompt: manual } = prompt({
    previewDeletion: async () => counted({ syncedCompanies: 0 }),
    deleteRecords,
  });
  await manual.offer(TARGET);
  expect(manual.state.block).toBe(false);

  const { prompt: noDomain } = prompt({
    previewDeletion: async () => counted({ domains: [] }),
    deleteRecords,
  });
  await noDomain.offer(TARGET);
  noDomain.setBlock(true);
  await noDomain.confirm();
  expect(deleteRecords).toHaveBeenLastCalledWith(
    expect.objectContaining({ blockDomains: false })
  );
});

it('asks again with new counts when the records changed, keeping the person’s block choice', async () => {
  const source = {
    previewDeletion: vi
      .fn<DeletionSource['previewDeletion']>()
      .mockResolvedValueOnce(counted())
      .mockResolvedValueOnce(counted({ contacts: 4, revision: 'r2' })),
    deleteRecords: vi
      .fn<DeletionSource['deleteRecords']>()
      .mockResolvedValueOnce({ ok: false, refusal: 'stale' })
      .mockResolvedValueOnce({ ok: true, value: DONE }),
  };
  const { prompt: deletion } = prompt(source);

  await deletion.offer(TARGET);
  deletion.setBlock(false);
  expect(await deletion.confirm()).toBe(false);
  expect(deletion.state).toMatchObject({
    phase: 'confirm',
    changed: true,
    block: false,
  });
  expect(deletion.state.preview?.contacts).toBe(4);

  expect(await deletion.confirm()).toBe(true);
  const [stale, fresh] = source.deleteRecords.mock.calls.map(
    ([input]) => input
  );
  expect(fresh).toMatchObject({
    preview: { revision: 'r2' },
    blockDomains: false,
  });
  expect(fresh.requestKey).not.toBe(stale.requestKey);
});

it('finishes an unanswered Delete as it was sent, and keeps a refusal in the confirmation', async () => {
  const source = {
    previewDeletion: vi.fn(async () => counted()),
    deleteRecords: vi
      .fn<DeletionSource['deleteRecords']>()
      .mockResolvedValueOnce({ ok: false, refusal: 'unconfirmed' })
      .mockResolvedValueOnce({ ok: false, refusal: 'failed' })
      .mockResolvedValueOnce({ ok: true, value: DONE }),
  };
  const { prompt: deletion } = prompt(source);

  await deletion.offer(TARGET);
  expect(await deletion.confirm()).toBe(false);
  expect(deletion.state).toMatchObject({
    phase: 'confirm',
    unconfirmed: true,
  });
  deletion.setBlock(false);
  expect(deletion.state.block).toBe(true);
  expect(await deletion.confirm()).toBe(false);
  expect(deletion.state).toMatchObject({
    phase: 'confirm',
    unconfirmed: true,
    refusal: 'failed',
  });
  deletion.setBlock(false);
  expect(deletion.state.block).toBe(true);
  expect(await deletion.confirm()).toBe(true);
  const sent = source.deleteRecords.mock.calls.map(([input]) => [
    input.requestKey,
    input.blockDomains,
  ]);
  expect(new Set(sent.map(([key]) => key)).size).toBe(1);
  expect(sent.map(([, block]) => block)).toEqual([true, true, true]);
});

it("keeps an unanswered Delete's block choice until new counts bring a new key", async () => {
  const source = {
    previewDeletion: vi
      .fn<DeletionSource['previewDeletion']>()
      .mockResolvedValueOnce(counted())
      .mockResolvedValueOnce({ ok: false, refusal: 'failed' })
      .mockResolvedValueOnce(counted({ revision: 'r2' })),
    deleteRecords: vi
      .fn<DeletionSource['deleteRecords']>()
      .mockResolvedValueOnce({ ok: false, refusal: 'unconfirmed' })
      .mockResolvedValueOnce({ ok: false, refusal: 'stale' })
      .mockResolvedValueOnce({ ok: false, refusal: 'stale' }),
  };
  const { prompt: deletion } = prompt(source);

  await deletion.offer(TARGET);
  await deletion.confirm();
  // The first attempt may still commit after a stale answer.
  expect(await deletion.confirm()).toBe(false);
  expect(deletion.state).toMatchObject({
    refusal: 'failed',
    unconfirmed: true,
  });
  deletion.setBlock(false);
  expect(deletion.state.block).toBe(true);

  expect(await deletion.confirm()).toBe(false);
  expect(deletion.state).toMatchObject({ changed: true, unconfirmed: false });
  deletion.setBlock(false);
  expect(deletion.state.block).toBe(false);
});

it('closes and says why when the records are gone or the caller may no longer delete them', async () => {
  const source = {
    previewDeletion: vi
      .fn<DeletionSource['previewDeletion']>()
      .mockResolvedValueOnce(counted())
      .mockResolvedValueOnce(counted())
      .mockResolvedValueOnce(counted())
      .mockResolvedValueOnce({ ok: false, refusal: 'unavailable' }),
    deleteRecords: vi
      .fn<DeletionSource['deleteRecords']>()
      .mockResolvedValueOnce({ ok: false, refusal: 'deletion_permission' })
      .mockResolvedValueOnce({ ok: false, refusal: 'permission' })
      .mockResolvedValueOnce({ ok: false, refusal: 'stale' }),
  };
  const { prompt: deletion, heard } = prompt(source);

  await deletion.offer(TARGET);
  expect(await deletion.confirm()).toBe(true);
  expect(heard.failed).toHaveBeenLastCalledWith('deletion_permission');
  expect(deletion.state.phase).toBe('closed');

  await deletion.offer(TARGET);
  expect(await deletion.confirm()).toBe(true);
  expect(heard.failed).toHaveBeenLastCalledWith('permission');
  expect(deletion.state.phase).toBe('closed');

  await deletion.offer(TARGET);
  expect(await deletion.confirm()).toBe(true);
  expect(heard.failed).toHaveBeenLastCalledWith('unavailable');
  expect(deletion.state.phase).toBe('closed');
  expect(heard.deleted).not.toHaveBeenCalled();
});

it('says why it could not count, and a dismissal retires a count still running', async () => {
  let answer: (result: RemovalResult<DeletionPreview>) => void = () => {};
  const source = {
    previewDeletion: vi
      .fn<DeletionSource['previewDeletion']>()
      .mockResolvedValueOnce({ ok: false, refusal: 'too_large' })
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            answer = resolve;
          })
      ),
    deleteRecords: vi.fn<DeletionSource['deleteRecords']>(),
  };
  const { prompt: deletion, heard } = prompt(source);

  await deletion.offer(TARGET);
  expect(heard.failed).toHaveBeenCalledWith('too_large');
  expect(deletion.state.phase).toBe('closed');

  const offered = deletion.offer(TARGET);
  expect(deletion.state.phase).toBe('checking');
  deletion.dismiss();
  answer(counted());
  await offered;
  expect(deletion.state.phase).toBe('closed');
  expect(await deletion.confirm()).toBe(false);
  expect(source.deleteRecords).not.toHaveBeenCalled();
});

it('reads again what a deletion changed only once its pages have left, even when leaving fails', async () => {
  const steps: string[] = [];
  const done = { ...DONE, refresh: () => steps.push('refresh') };

  await leaveDeletion(done, async (deleted) => {
    await Promise.resolve();
    steps.push(`left ${deleted.companies.join()}`);
  });
  await expect(
    leaveDeletion(done, async () => {
      await Promise.resolve();
      throw new Error('split closed');
    })
  ).rejects.toThrow('split closed');

  expect(steps).toEqual(['left company-1', 'refresh', 'refresh']);
});
