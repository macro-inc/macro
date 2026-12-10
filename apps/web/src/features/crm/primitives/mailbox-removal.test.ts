import { createRoot } from 'solid-js';
import { expect, it, vi } from 'vitest';
import type { MailboxRemovalSource } from '../context/crm-sources';
import type {
  RemovalDone,
  RemovalPreview,
  RemovalResult,
  RestoreDone,
} from '../core/mailbox-removal';
import { createRemovalPrompt, createTrashRestore } from './mailbox-removal';

type RemovalSource = Pick<MailboxRemovalSource, 'preview' | 'remove'>;

const MAILBOX = {
  linkId: 'link-1',
  email: 'sam@acme.example',
  userId: 'macro|sam@acme.example',
  sharing: true,
};

const counted = (
  companies: number,
  contacts: number,
  revision = 'r1'
): RemovalResult<RemovalPreview> => ({
  ok: true,
  value: {
    mailbox: MAILBOX,
    companies,
    contacts,
    archivedCompanies: 0,
    revision,
  },
});

function notices() {
  return { removed: vi.fn(), nothing: vi.fn(), failed: vi.fn() };
}

function prompt(source: RemovalSource) {
  const heard = notices();
  const created = createRoot(() => createRemovalPrompt(source, heard));
  return { prompt: created, heard };
}

it('removes exactly what it counted, and says so', async () => {
  const source = {
    preview: vi.fn(async () => counted(2, 5)),
    remove: vi.fn(
      async (): Promise<RemovalResult<RemovalDone>> => ({
        ok: true,
        value: { removalId: 'removal-1', companies: 2, contacts: 5 },
      })
    ),
  };
  const { prompt: removal, heard } = prompt(source);

  await removal.offer('link-1');
  expect(removal.state.phase).toBe('confirm');
  expect(removal.state.preview?.companies).toBe(2);

  await removal.confirm();
  expect(source.remove).toHaveBeenCalledWith({
    preview: expect.objectContaining({ revision: 'r1', companies: 2 }),
    requestKey: expect.any(String),
  });
  expect(heard.removed).toHaveBeenCalledWith({
    removalId: 'removal-1',
    companies: 2,
    contacts: 5,
  });
  expect(removal.state.phase).toBe('closed');
});

it('asks nothing when the mailbox added nothing only it holds', async () => {
  const source = { preview: vi.fn(async () => counted(0, 0)), remove: vi.fn() };
  const { prompt: removal, heard } = prompt(source);

  await removal.offer('link-1');
  expect(removal.state.phase).toBe('closed');
  expect(heard.nothing).toHaveBeenCalledOnce();
});

it('asks again with the new counts and a new request key when the counts went stale', async () => {
  const source = {
    preview: vi
      .fn()
      .mockResolvedValueOnce(counted(2, 5, 'r1'))
      .mockResolvedValueOnce(counted(1, 5, 'r2')),
    remove: vi
      .fn()
      .mockResolvedValueOnce({ ok: false, refusal: 'stale' })
      .mockResolvedValueOnce({
        ok: true,
        value: { removalId: 'removal-1', companies: 1, contacts: 5 },
      }),
  };
  const { prompt: removal, heard } = prompt(source);

  await removal.offer('link-1');
  await removal.confirm();
  expect(removal.state).toMatchObject({ phase: 'confirm', changed: true });
  expect(removal.state.preview?.companies).toBe(1);
  expect(heard.removed).not.toHaveBeenCalled();

  await removal.confirm();
  const [first, second] = source.remove.mock.calls.map(([input]) => input);
  expect(second.preview.revision).toBe('r2');
  expect(second.requestKey).not.toBe(first.requestKey);
});

it('retries an unanswered removal with the same request key, so it never removes twice', async () => {
  const source = {
    preview: vi.fn(async () => counted(2, 5)),
    remove: vi
      .fn()
      .mockResolvedValueOnce({ ok: false, refusal: 'unconfirmed' })
      .mockResolvedValueOnce({
        ok: true,
        value: { removalId: 'removal-1', companies: 2, contacts: 5 },
      }),
  };
  const { prompt: removal } = prompt(source);

  await removal.offer('link-1');
  await removal.confirm();
  expect(removal.state).toMatchObject({ phase: 'confirm', unconfirmed: true });

  await removal.confirm();
  const [first, second] = source.remove.mock.calls.map(([input]) => input);
  expect(second.requestKey).toBe(first.requestKey);
  expect(removal.state.phase).toBe('closed');
});

it('closes and says why when the server refuses the removal', async () => {
  const source = {
    preview: vi.fn(async () => counted(2, 5)),
    remove: vi.fn(
      async (): Promise<RemovalResult<RemovalDone>> => ({
        ok: false,
        refusal: 'permission',
      })
    ),
  };
  const { prompt: removal, heard } = prompt(source);

  await removal.offer('link-1');
  await removal.confirm();
  expect(heard.failed).toHaveBeenCalledWith('permission', 'remove');
  expect(removal.state.phase).toBe('closed');
});

it('drops a count that was dismissed before it came back', async () => {
  let answer: (result: RemovalResult<RemovalPreview>) => void = () => {};
  const source = {
    preview: vi.fn(
      () =>
        new Promise<RemovalResult<RemovalPreview>>((resolve) => {
          answer = resolve;
        })
    ),
    remove: vi.fn(),
  };
  const { prompt: removal, heard } = prompt(source);

  const offered = removal.offer('link-1');
  expect(removal.state.phase).toBe('checking');
  expect(removal.state.linkId).toBe('link-1');
  removal.dismiss();
  answer(counted(2, 5));
  await offered;
  expect(removal.state.phase).toBe('closed');
  expect(removal.state.linkId).toBeNull();
  expect(heard.nothing).not.toHaveBeenCalled();
});

it('restores one request at a time and reports what came back', async () => {
  const done: RestoreDone = {
    counted: true,
    restoredCompanies: 1,
    restoredContacts: 2,
    skippedCompanies: 0,
    skippedContacts: 0,
    remaining: 0,
  };
  let answer: (result: RemovalResult<RestoreDone>) => void = () => {};
  const source = {
    restore: vi.fn(
      () =>
        new Promise<RemovalResult<RestoreDone>>((resolve) => {
          answer = resolve;
        })
    ),
  };
  const heard = { restored: vi.fn(), failed: vi.fn() };
  const restore = createRoot(() => createTrashRestore(source, heard));

  const first = restore.restore({ removalId: 'removal-1' });
  expect(restore.busy()).toBe('removal-1');
  expect(await restore.restore({ removalId: 'removal-1' })).toBeUndefined();
  answer({ ok: true, value: done });
  expect(await first).toEqual(done);
  expect(source.restore).toHaveBeenCalledOnce();
  expect(heard.restored).toHaveBeenCalledWith(done);
  expect(restore.busy()).toBeUndefined();
});
