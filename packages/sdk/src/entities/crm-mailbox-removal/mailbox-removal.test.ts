import { describe, expect, test } from 'bun:test';
import type { MacroClient } from '../../utils/client';
import { Company } from '../crm/company';
import { Contact } from '../crm/contact';
import { Link } from '../email/link';
import {
  CrmSharedMailboxNamespace,
  CrmTrashNamespace,
  CrmTrashRemoval,
} from './mailbox-removal';

const LINK = '0192d1a0-0000-7000-8000-000000000045';
const REMOVAL = '0192d1a0-0000-7000-8000-0000000000aa';
const DELETION = '0192d1a0-0000-7000-8000-0000000000bb';
const COMPANY = '0192d1a0-0000-7000-8000-000000000101';
const CONTACT = '0192d1a0-0000-7000-8000-000000000201';
const MAILBOX = {
  linkId: LINK,
  email: 'sam@acme.example',
  userId: 'macro|sam@acme.example',
  sharing: true,
};

function recording(listed: Record<string, unknown>[] = [MAILBOX]) {
  const calls: Array<{ name: string; args: unknown }> = [];
  let detailReads = 0;
  const client = {
    storage: {
      listCrmSharedMailboxes: async () => {
        calls.push({ name: 'list', args: undefined });
        return { data: listed };
      },
      previewCrmMailboxRemoval: async (args: unknown) => {
        calls.push({ name: 'preview', args });
        return {
          data: {
            mailbox: MAILBOX,
            companies: 2,
            contacts: 5,
            archivedCompanies: 1,
            revision: 'r1',
          },
        };
      },
      removeCrmMailboxRecords: async (args: unknown) => {
        calls.push({ name: 'remove', args });
        return {
          data: {
            removalId: REMOVAL,
            companies: [COMPANY],
            contacts: [CONTACT],
            stoppedSharing: true,
            purgeAfter: '2027-01-01T00:00:00Z',
          },
        };
      },
      previewCrmRecordDeletion: async (args: unknown) => {
        calls.push({ name: 'previewDeletion', args });
        return {
          data: {
            companies: 1,
            contacts: 3,
            pipelines: 2,
            discussions: 0,
            domains: ['northwind.example'],
            syncedCompanies: 1,
            revision: 'd1',
          },
        };
      },
      deleteCrmRecords: async (args: unknown) => {
        calls.push({ name: 'delete', args });
        return {
          data: {
            removalId: DELETION,
            companies: [COMPANY],
            contacts: [CONTACT],
            blockedDomains: ['northwind.example'],
            purgeAfter: '2027-01-01T00:00:00Z',
          },
        };
      },
      listCrmTrash: async () => ({
        data: [
          {
            id: DELETION,
            kind: 'deletion',
            linkId: null,
            mailbox: null,
            mailboxUserId: null,
            removedBy: 'macro|lee@acme.example',
            removedAt: '2026-12-03T00:00:00Z',
            purgeAfter: '2027-01-02T00:00:00Z',
            companies: 1,
            contacts: 2,
          },
          {
            id: REMOVAL,
            kind: 'mailbox',
            linkId: LINK,
            mailbox: MAILBOX.email,
            mailboxUserId: MAILBOX.userId,
            removedBy: 'macro|lee@acme.example',
            removedAt: '2026-12-02T00:00:00Z',
            purgeAfter: '2027-01-01T00:00:00Z',
            companies: 1,
            contacts: 3,
          },
        ],
      }),
      getCrmTrashRemoval: async () => {
        detailReads += 1;
        return {
          data: {
            removal: { id: REMOVAL },
            companies: [
              {
                id: COMPANY,
                name: 'Northwind',
                domain: 'northwind.example',
                contacts: 2,
                hidden: true,
              },
            ],
            contacts: [
              {
                id: CONTACT,
                name: null,
                email: 'avery@solo.example',
                companyId: null,
                hidden: false,
              },
            ],
          },
        };
      },
      restoreCrmTrashRecords: async (args: unknown) => {
        calls.push({ name: 'restore', args });
        return {
          data: {
            restoredCompanies: [COMPANY],
            restoredContacts: [],
            skippedCompanies: 0,
            skippedContacts: 1,
            remainingCompanies: 0,
            remainingContacts: 1,
            conflicts: [
              {
                record: { type: 'contact', id: CONTACT },
                reason: 'address_in_use',
              },
            ],
          },
        };
      },
    },
  } as unknown as MacroClient;
  return { calls, client, detailReads: () => detailReads };
}

describe('crm mailbox removal', () => {
  test('lists shared mailboxes as inbox and owner handles', async () => {
    const { client } = recording();
    const [mailbox] = await new CrmSharedMailboxNamespace(client).list();

    expect(mailbox?.inbox).toBeInstanceOf(Link);
    expect(mailbox?.inbox.id).toBe(LINK);
    expect(mailbox?.owner.id).toBe(MAILBOX.userId);
    expect(mailbox?.sharing).toBe(true);
    expect(mailbox?.isSharedInbox).toBe(false);
  });

  test('maps isSharedInbox for promoted shared inboxes', async () => {
    const sharedLink = '0192d1a0-0000-7000-8000-000000000099';
    const { client } = recording([
      {
        linkId: sharedLink,
        email: 'shared@example.com',
        userId: 'macro|shared@example.com',
        sharing: true,
        isSharedInbox: true,
      },
    ]);
    const [mailbox] = await new CrmSharedMailboxNamespace(client).list();
    expect(mailbox?.inbox.id).toBe(sharedLink);
    expect(mailbox?.isSharedInbox).toBe(true);
  });

  test('removes exactly the previewed records and returns handles to them', async () => {
    const { calls, client } = recording();
    const mailboxes = new CrmSharedMailboxNamespace(client);
    const inbox = Link.byId(client, LINK);

    const preview = await mailboxes.previewRemoval(inbox);
    expect(preview.archivedCompanies).toBe(1);
    const outcome = await mailboxes.removeAddedRecords({
      inbox,
      revision: preview.revision,
      requestKey: '0192d1a0-0000-7000-8000-0000000000ff',
    });

    expect(calls.map((call) => call.args)).toEqual([
      { body: { linkId: LINK } },
      {
        body: {
          linkId: LINK,
          revision: 'r1',
          requestKey: '0192d1a0-0000-7000-8000-0000000000ff',
        },
      },
    ]);
    expect(outcome.removal).toBeInstanceOf(CrmTrashRemoval);
    expect(outcome.removal?.id).toBe(REMOVAL);
    expect(outcome.companies[0]).toBeInstanceOf(Company);
    expect(outcome.contacts[0]).toBeInstanceOf(Contact);
    expect(outcome.stoppedSharing).toBe(true);
  });

  test('makes a new request key for each removal it is not given one for', async () => {
    const { calls, client } = recording();
    const mailboxes = new CrmSharedMailboxNamespace(client);
    const inbox = Link.byId(client, LINK);

    await mailboxes.removeAddedRecords({ inbox, revision: 'r1' });
    await mailboxes.removeAddedRecords({ inbox, revision: 'r1' });

    const [first, second] = calls.map(
      (call) => (call.args as { body: { requestKey: string } }).body.requestKey,
    );
    expect(first).toMatch(/^[0-9a-f-]{36}$/);
    expect(second).not.toBe(first);
  });

  test('reads a removal’s records as handles', async () => {
    const { client } = recording();
    const [, entry] = await new CrmTrashNamespace(client).list();
    if (!entry) throw new Error('the Trash listed nothing');
    const records = await entry.removal.records();

    expect(entry.removedBy.id).toBe('macro|lee@acme.example');
    expect(records.companies[0]?.company.id).toBe(COMPANY);
    expect(records.companies[0]?.people).toBe(2);
    expect(records.companies[0]?.archived).toBe(true);
    expect(records.contacts[0]?.name).toBeUndefined();
    expect(records.contacts[0]?.company).toBeUndefined();
  });

  test('restores the named records by type and rereads the removal after', async () => {
    const { calls, client, detailReads } = recording();
    const removal = CrmTrashRemoval.byId(client, REMOVAL);
    await removal.records();

    const outcome = await removal.restore([
      Company.byId(client, COMPANY),
      Contact.byId(client, CONTACT),
    ]);
    await removal.records();

    expect(calls.at(-1)?.args).toEqual({
      path: { removal_id: REMOVAL },
      body: {
        records: [
          { type: 'company', id: COMPANY },
          { type: 'contact', id: CONTACT },
        ],
      },
    });
    expect(outcome.restoredCompanies[0]?.id).toBe(COMPANY);
    expect(outcome.skippedContacts).toBe(1);
    expect(outcome.conflicts).toHaveLength(1);
    expect(outcome.conflicts[0]?.record).toBeInstanceOf(Contact);
    expect(outcome.conflicts[0]?.record.id).toBe(CONTACT);
    expect(outcome.conflicts[0]?.reason).toBe('address_in_use');
    expect(detailReads()).toBe(2);
  });

  test('restores everything when no records are named', async () => {
    const { calls, client } = recording();
    await CrmTrashRemoval.byId(client, REMOVAL).restore();

    expect(calls.at(-1)?.args).toEqual({
      path: { removal_id: REMOVAL },
      body: { records: undefined },
    });
  });
});

describe('crm record deletion', () => {
  test('deletes exactly the previewed records and returns handles to them', async () => {
    const { calls, client } = recording();
    const trash = new CrmTrashNamespace(client);
    const records = [
      Company.byId(client, COMPANY),
      Contact.byId(client, CONTACT),
    ];

    const preview = await trash.previewDeletion(records);
    const outcome = await trash.deleteRecords({
      records,
      revision: preview.revision,
      blockDomains: true,
      requestKey: '0192d1a0-0000-7000-8000-0000000000fe',
    });

    const named = [
      { type: 'company', id: COMPANY },
      { type: 'contact', id: CONTACT },
    ];
    expect(calls.map((call) => call.args)).toEqual([
      { body: { records: named } },
      {
        body: {
          records: named,
          revision: 'd1',
          requestKey: '0192d1a0-0000-7000-8000-0000000000fe',
          blockDomains: true,
        },
      },
    ]);
    expect(preview.pipelines).toBe(2);
    expect(preview.domains).toEqual(['northwind.example']);
    expect(outcome.removal).toBeInstanceOf(CrmTrashRemoval);
    expect(outcome.removal.id).toBe(DELETION);
    expect(outcome.companies[0]).toBeInstanceOf(Company);
    expect(outcome.contacts[0]).toBeInstanceOf(Contact);
    expect(outcome.blockedDomains).toEqual(['northwind.example']);
  });

  test('blocks no domain unless asked', async () => {
    const { calls, client } = recording();
    await new CrmTrashNamespace(client).deleteRecords({
      records: [Company.byId(client, COMPANY)],
      revision: 'd1',
    });

    const body = (calls.at(-1)?.args as { body: Record<string, unknown> }).body;
    expect(body.blockDomains).toBe(false);
    expect(body.requestKey).toMatch(/^[0-9a-f-]{36}$/);
  });

  test('lists a deletion without a mailbox', async () => {
    const { client } = recording();
    const [deletion, removal] = await new CrmTrashNamespace(client).list();

    expect(deletion?.kind).toBe('deletion');
    expect(deletion?.inbox).toBeUndefined();
    expect(deletion?.mailbox).toBeUndefined();
    expect(deletion?.mailboxOwner).toBeUndefined();
    expect(removal?.kind).toBe('mailbox');
    expect(removal?.inbox?.id).toBe(LINK);
    expect(removal?.mailboxOwner?.id).toBe(MAILBOX.userId);
  });
});
