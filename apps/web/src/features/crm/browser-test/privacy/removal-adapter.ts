import { type Accessor, createMemo, createSignal } from 'solid-js';
import type { CrmQuery, MailboxRemovalSource } from '../../context/crm-sources';
import type {
  RemovalDone,
  RemovalPreview,
  RemovalResult,
  SharedMailbox,
  TrashCompany,
  TrashContact,
  TrashRemoval,
  TrashRemovalDetail,
} from '../../core/mailbox-removal';

// Made-up mailboxes and records: the member's own, and a teammate's that
// still shares. Each removes the records listed under its link; as on the
// server, only an admin's removal takes archived companies, and members see
// no archived records in the Trash.
const params = new URLSearchParams(location.search);
const ADMIN = params.has('admin');
const OWN_LINK = '00000000-0000-4000-8000-000000000045';
const TEAMMATE_LINK = '00000000-0000-4000-8000-000000000049';

type Added = { companies: TrashCompany[]; contacts: TrashContact[] };

const ADDED: Record<string, Added> = {
  [OWN_LINK]: {
    companies: [
      {
        id: 'company-northwind',
        name: 'Northwind Traders',
        domain: 'northwind.example',
        contacts: 2,
        hidden: false,
      },
      {
        id: 'company-contoso',
        name: 'Contoso',
        domain: 'contoso.example',
        contacts: 1,
        hidden: false,
      },
      {
        id: 'company-fabrikam',
        name: null,
        domain: 'fabrikam.example',
        contacts: 0,
        hidden: true,
      },
    ],
    contacts: [
      {
        id: 'contact-avery',
        name: 'Avery Chen',
        email: 'avery@solo.example',
        hidden: false,
      },
      {
        id: 'contact-morgan',
        name: 'Morgan Diaz',
        email: 'morgan@solo.example',
        hidden: true,
      },
    ],
  },
  [TEAMMATE_LINK]: {
    companies: [
      {
        id: 'company-tailspin',
        name: 'Tailspin Toys',
        domain: 'tailspin.example',
        contacts: 3,
        hidden: false,
      },
      {
        id: 'company-litware',
        name: 'Litware',
        domain: 'litware.example',
        contacts: 1,
        hidden: false,
      },
      {
        id: 'company-adventure-works',
        name: 'Adventure Works',
        domain: 'adventure-works.example',
        contacts: 1,
        hidden: true,
      },
    ],
    contacts: [
      {
        id: 'contact-jordan',
        name: 'Jordan Lee',
        email: 'jordan@solo.example',
        hidden: false,
      },
    ],
  },
};

const total = (added: Added) => ({
  companies: added.companies.length,
  contacts:
    added.contacts.length +
    added.companies.reduce((sum, company) => sum + company.contacts, 0),
});

/** What this caller's removal would take from what a mailbox added. */
const eligible = (added: Added): Added => ({
  companies: added.companies.filter((company) => ADMIN || !company.hidden),
  contacts: added.contacts,
});

const revision = (linkId: string, added: Added) => {
  const counts = total(added);
  return `${linkId}:${counts.companies}:${counts.contacts}`;
};

const [mailboxes, setMailboxes] = createSignal<SharedMailbox[]>(
  params.has('removal-empty')
    ? []
    : [
        {
          linkId: OWN_LINK,
          email: 'member@example.com',
          userId: 'macro|member@example.com',
          sharing: params.has('contributing'),
        },
        {
          linkId: TEAMMATE_LINK,
          email: 'riley@example.com',
          userId: 'macro|riley@example.com',
          sharing: true,
        },
      ]
);
/** Two earlier removals of the member's mailbox, one day apart. */
const earlier = (day: string, added: Added): TrashRemovalDetail => ({
  removal: {
    id: `removal-${day}`,
    linkId: OWN_LINK,
    mailbox: 'member@example.com',
    mailboxUserId: 'macro|member@example.com',
    removedBy: 'macro|member@example.com',
    removedAt: `2026-11-${day}T09:30:00Z`,
    purgeAfter: `2026-12-${day}T09:30:00Z`,
    ...total(added),
  },
  ...added,
});
const person = (id: string, name: string): TrashContact => ({
  id: `contact-${id}`,
  name,
  email: `${id}@solo.example`,
  hidden: false,
});
const [removals, setRemovals] = createSignal<TrashRemovalDetail[]>(
  params.has('trash-twice')
    ? [
        earlier('29', { companies: [], contacts: [person('quinn', 'Quinn')] }),
        earlier('28', {
          companies: [
            {
              id: 'company-tailspin',
              name: 'Tailspin Toys',
              domain: 'tailspin.example',
              contacts: 2,
              hidden: false,
            },
          ],
          contacts: [person('sasha', 'Sasha')],
        }),
      ]
    : []
);
export const [removalCalls, setRemovalCalls] = createSignal<string[]>([]);
let staleOnce = params.has('removal-stale');
/** Each request key's answer, which a retry with that key gets again. */
const answered = new Map<string, RemovalDone>();
const [readsFail, setReadsFail] = createSignal(false);
let finishRestore: () => void = () => {};
let finishCount: () => void = () => {};

/** Every later read of shared mailboxes and the Trash fails until Try again. */
export function failReads() {
  setReadsFail(true);
}

/** Lets the count that `count-held` keeps waiting answer. */
export function releaseCount() {
  finishCount();
}

/** Lets the restore that `restore-held` keeps waiting answer. */
export function releaseRestore() {
  finishRestore();
}

const held = () =>
  params.has('restore-held')
    ? new Promise<void>((resolve) => {
        finishRestore = resolve;
      })
    : Promise.resolve();

function record(call: string) {
  setRemovalCalls((calls) => [...calls, call]);
}

type Read<T> = { status: 'pending' | 'success' | 'error'; data?: T };

/**
 * A read as TanStack reports it: a failed read keeps the last answer it had,
 * and one that never answered has no data and is no longer pending.
 */
function query<T>(read: Accessor<T | undefined>): CrmQuery<T> {
  const state = createMemo<Read<T>>(
    (last) => {
      if (readsFail()) return { status: 'error', data: last.data };
      const data = read();
      return data === undefined
        ? { status: 'pending' }
        : { status: 'success', data };
    },
    { status: 'pending' }
  );
  return {
    get data() {
      return state().data;
    },
    get isSuccess() {
      return state().status === 'success';
    },
    get isPending() {
      return state().status === 'pending';
    },
    isLoading: false,
    get isError() {
      return state().status === 'error';
    },
    refetch: async () => {
      setReadsFail(false);
    },
  };
}

function preview(linkId: string): RemovalResult<RemovalPreview> {
  const mailbox = mailboxes().find((entry) => entry.linkId === linkId);
  if (!mailbox) return { ok: false, refusal: 'unavailable' };
  const added = params.has('removal-nothing')
    ? { companies: [], contacts: [] }
    : eligible(ADDED[linkId]);
  return {
    ok: true,
    value: {
      mailbox,
      ...total(added),
      archivedCompanies: added.companies.filter((company) => company.hidden)
        .length,
      revision: revision(linkId, added),
    },
  };
}

function summary(detail: TrashRemovalDetail): TrashRemoval {
  return { ...detail.removal, ...total(detail) };
}

export const removalSource: MailboxRemovalSource = {
  createSharedMailboxes: (enabled) =>
    query(() => (enabled() ? mailboxes() : undefined)),
  createTrash: (enabled) =>
    query(() => (enabled() ? removals().map(summary) : undefined)),
  createTrashRemoval: (removalId) =>
    query(() => {
      const id = removalId();
      if (!id) return undefined;
      const detail = removals().find((entry) => entry.removal.id === id);
      if (!detail) return null;
      return {
        removal: summary(detail),
        companies: detail.companies.filter(
          (company) => ADMIN || !company.hidden
        ),
        contacts: detail.contacts.filter((contact) => ADMIN || !contact.hidden),
      };
    }),
  preview: async (linkId) => {
    record(`preview ${linkId}`);
    if (params.has('count-held')) {
      await new Promise<void>((resolve) => {
        finishCount = resolve;
      });
      record('count answered');
    }
    return preview(linkId);
  },
  remove: async ({ preview: shown, requestKey }) => {
    record(`remove ${shown.mailbox.linkId} ${shown.revision}`);
    const replayed = answered.get(requestKey);
    if (replayed) return { ok: true, value: replayed };
    if (staleOnce) {
      staleOnce = false;
      const added = ADDED[shown.mailbox.linkId];
      added.companies = added.companies.filter(
        (company) => company.id !== 'company-contoso'
      );
      return { ok: false, refusal: 'stale' };
    }
    const linkId = shown.mailbox.linkId;
    const added = eligible(ADDED[linkId]);
    const counts = total(added);
    if (shown.revision !== revision(linkId, added))
      return { ok: false, refusal: 'stale' };
    setMailboxes((entries) =>
      entries.map((entry) =>
        entry.linkId === linkId ? { ...entry, sharing: false } : entry
      )
    );
    const id = `removal-${requestKey.slice(0, 8)}`;
    setRemovals((entries) => [
      {
        removal: {
          id,
          linkId,
          mailbox: shown.mailbox.email,
          mailboxUserId: shown.mailbox.userId,
          removedBy: 'macro|member@example.com',
          removedAt: '2026-12-02T15:00:00Z',
          purgeAfter: '2027-01-01T15:00:00Z',
          ...counts,
        },
        companies: added.companies,
        contacts: added.contacts,
      },
      ...entries,
    ]);
    ADDED[linkId] = {
      companies: ADDED[linkId].companies.filter(
        (company) => !added.companies.includes(company)
      ),
      contacts: [],
    };
    const done = { removalId: id, ...counts };
    answered.set(requestKey, done);
    return { ok: true, value: done };
  },
  restore: async ({ removalId, records }) => {
    record(
      `restore ${removalId} ${records?.map((entry) => entry.id).join(',') ?? 'all'}`
    );
    await held();
    const detail = removals().find((entry) => entry.removal.id === removalId);
    if (!detail) return { ok: false, refusal: 'unavailable' };
    const named = (id: string) =>
      !records || records.some((entry) => entry.id === id);
    const back =
      params.has('restore-skips') && !records ? detail.companies[0] : undefined;
    const restored: Added = {
      companies: detail.companies.filter(
        (company) => named(company.id) && company !== back
      ),
      contacts: detail.contacts.filter((contact) => named(contact.id)),
    };
    const left: TrashRemovalDetail = {
      ...detail,
      companies: detail.companies.filter((company) => !named(company.id)),
      contacts: detail.contacts.filter((contact) => !named(contact.id)),
    };
    const remaining = total(left);
    const inventory = ADDED[detail.removal.linkId];
    inventory.companies.push(...restored.companies);
    inventory.contacts.push(...restored.contacts);
    setRemovals((entries) =>
      remaining.companies + remaining.contacts === 0
        ? entries.filter((entry) => entry.removal.id !== removalId)
        : entries.map((entry) =>
            entry.removal.id === removalId ? left : entry
          )
    );
    const counts = total(restored);
    return {
      ok: true,
      value: {
        counted: true,
        restoredCompanies: counts.companies,
        restoredContacts: counts.contacts,
        skippedCompanies: back ? 1 : 0,
        skippedContacts: back?.contacts ?? 0,
        remaining: remaining.companies + remaining.contacts,
      },
    };
  },
};
