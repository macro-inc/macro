import '@app/index.css';
import { toast } from '@core/component/Toast/Toast';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { applyTheme } from '../../theme/utils/themeUtils';
import { type CrmContext, CrmProvider } from '../context/crm-context';
import {
  type MergeAnswer,
  type MergeCandidate,
  type MergeCommands,
  type MergeGroupedPerson,
  type MergePeopleGroup,
  type MergeRecordType,
  type MergeReview,
  mergedNotice,
  mergeName,
} from '../core/merge';
import { MergeDialog } from '../views/merge-dialog';

// The real merge dialog over scripted answers, with made-up companies and
// people. `drop=review,commit` loses the first answer of each, as a dropped
// connection does (no merge code comes back); `refuse=<code>` refuses every
// review with that server code. A commit made offline waits for the
// connection, as the app's mutation queue holds it, then answers, refused
// with `commitRefuse=<code>` when given. `holdOnline=1` holds a commit made
// online too, as the queue does during a cache owner handoff, until the page
// gets a `release-held` event. `people=1` gives the companies two groups of
// people who share an address, merged in the same merge; `people=archived`
// archives one of them, which keeps the block until she is restored;
// `people=grows` files a third Imani with the address before the second
// review, so her group grows. `namesakes=1` gives both people one name, and
// the review names each record with its address or domain, as the server
// tells namesakes apart; people also differ in Title, so the review names the
// one whose title is dropped. `Announced` shows what the app's toast says.
const params = new URLSearchParams(location.search);
applyTheme(params.get('theme') === 'dark' ? 'Macro Dark' : 'Macro Light');
document.documentElement.dataset.touchDevice = String(isTouchDevice());
const recordType: MergeRecordType =
  params.get('kind') === 'contact' ? 'contact' : 'company';
const drops = (params.get('drop') ?? '').split(',');
const refuse = params.get('refuse');
const commitRefuse = params.get('commitRefuse');
const holdOnline = params.get('holdOnline') === '1';
const sharedPeople = params.get('people');
const restoreFails = params.get('restoreFails') === '1';
const namesakes = params.get('namesakes') === '1';

const online = () =>
  new Promise<void>((resolve) => {
    if (navigator.onLine) resolve();
    else window.addEventListener('online', () => resolve(), { once: true });
  });

const released = () =>
  new Promise<void>((resolve) => {
    window.addEventListener('release-held', () => resolve(), { once: true });
  });

// Focus comes back once the dialog closes: to the row of the record kept, or
// else to the first record's, where the merge was opened.
const returnFocus = (keptId: string | undefined) => {
  document
    .querySelector<HTMLElement>(
      `[data-record-row="${keptId ?? RECORDS[recordType][0]!.id}"]`
    )
    ?.focus();
};

const RECORDS: Record<MergeRecordType, MergeCandidate[]> = {
  company: [
    {
      id: 'northwind',
      name: 'Northwind Ceramics',
      identifiers: ['northwind.example'],
    },
    {
      id: 'northwind-ltd',
      name: 'Northwind Ltd',
      identifiers: ['northwind-ltd.example'],
    },
  ],
  contact: [
    {
      id: 'imani',
      name: 'Imani Oduya',
      identifiers: ['imani@northwind.example'],
      company: 'Northwind Ceramics',
    },
    {
      id: 'imani-o',
      name: namesakes ? 'Imani Oduya' : 'Imani O.',
      identifiers: ['imani.o@home.example'],
      company: null,
    },
  ],
};

/** People under both companies, two to an address. */
const SHARED: MergeGroupedPerson[][] = [
  [
    {
      contactId: 'imani-ceramics',
      name: 'Imani Oduya',
      companyId: 'northwind',
      addresses: ['imani@northwind.example'],
      archived: false,
    },
    {
      contactId: 'imani-ltd',
      name: 'Imani Oduya',
      companyId: 'northwind-ltd',
      addresses: ['imani@northwind.example', 'imani@northwind-ltd.example'],
      archived: sharedPeople === 'archived',
    },
  ],
  [
    {
      contactId: 'sam-ceramics',
      name: 'Sam Reyes',
      companyId: 'northwind',
      addresses: ['sam@northwind.example'],
      archived: false,
    },
    {
      contactId: 'sam-ltd',
      name: 'Samuel Reyes',
      companyId: 'northwind-ltd',
      addresses: ['sam@northwind.example'],
      archived: false,
    },
  ],
];

const LATE_IMANI: MergeGroupedPerson = {
  contactId: 'imani-new',
  name: 'Imani O.',
  companyId: 'northwind-ltd',
  addresses: ['imani@northwind.example'],
  archived: false,
};

/** The groups as a company merge keeping `survivorId` reviews them. */
function peopleMergesOf(survivorId: string, keepPeople: string[]) {
  const shared =
    sharedPeople === 'grows' && keepPeople.length > 0
      ? [[...SHARED[0]!, LATE_IMANI], SHARED[1]!]
      : SHARED;
  const groups: MergePeopleGroup[] = shared.map((people, index) => {
    const keep =
      people.find((person) => keepPeople.includes(person.contactId)) ??
      people.find((person) => person.companyId === survivorId)!;
    const others = people.filter((person) => person !== keep);
    const archived = people.filter((person) => person.archived);
    return {
      addresses: [people[0]!.addresses[0]!],
      people,
      keep: keep.contactId,
      blocked:
        archived.length > 0
          ? {
              kind: 'archived_people',
              contactIds: archived.map((person) => person.contactId),
            }
          : null,
      review:
        archived.length > 0
          ? null
          : {
              survivor: { id: keep.contactId, name: keep.name ?? '' },
              sources: others.map((person) => ({
                id: person.contactId,
                name: person.name ?? '',
              })),
              identifiers: [
                ...new Set(
                  [keep, ...others].flatMap((person) => person.addresses)
                ),
              ],
              moves: {
                contacts: 0,
                pipelineEntries: index === 0 ? 1 : 0,
                references: 1,
                discussionMessages: 0,
              },
              sharedPipelines: [],
              conflicts:
                index === 1
                  ? [
                      {
                        propertyId: 'title',
                        propertyName: 'Title',
                        kept:
                          keep.name === 'Sam Reyes'
                            ? 'Head of Ops'
                            : 'Ops lead',
                        dropped: others.map((person) => ({
                          recordId: person.contactId,
                          value:
                            keep.name === 'Sam Reyes'
                              ? 'Ops lead'
                              : 'Head of Ops',
                        })),
                      },
                    ]
                  : [],
              sharingRules:
                index === 0 ? { teammates: 1, keepFits: true } : null,
            },
    };
  });
  return {
    blocked: {
      kind: 'same_address_people' as const,
      people: shared.flat().map((person) => ({
        contactId: person.contactId,
        name: person.name,
        address: person.addresses[0]!,
        recordId: person.companyId,
        archived: person.archived,
      })),
    },
    peopleMerges: { groups, maxGroups: 50 },
  };
}

function reviewOf(
  survivorId: string,
  sourceIds: string[],
  keepPeople: string[] = []
): MergeReview {
  const named = (id: string) =>
    RECORDS[recordType].find((record) => record.id === id)!;
  const record = (id: string) => ({
    id,
    name: named(id).name,
    ...(namesakes
      ? { label: `${named(id).name} (${named(id).identifiers[0]})` }
      : {}),
  });
  return {
    revision: keepPeople.length > 0 ? `r1:${keepPeople.join(',')}` : 'r1',
    survivor: record(survivorId),
    sources: sourceIds.map(record),
    identifiers: [survivorId, ...sourceIds].flatMap(
      (id) => named(id).identifiers
    ),
    moves: {
      contacts: 0,
      pipelineEntries: 1,
      references: 2,
      discussionMessages: 0,
    },
    sharedPipelines: [],
    conflicts:
      namesakes && recordType === 'contact'
        ? [
            {
              propertyId: 'title',
              propertyName: 'Title',
              kept: 'Ops lead',
              dropped: sourceIds.map((recordId) => ({
                recordId,
                value: 'Head of Ops',
              })),
            },
          ]
        : [],
    emailSync: { survivorSyncs: true, keptOut: [] },
    sharingRules: sharedPeople ? null : { teammates: 1, keepFits: true },
    blocked: null,
    ...(sharedPeople && recordType === 'company'
      ? peopleMergesOf(survivorId, keepPeople)
      : {}),
  };
}

function Fixture() {
  const [open, setOpen] = createSignal(true);
  const [calls, setCalls] = createSignal<string[]>([]);
  const [merged, setMerged] = createSignal('');
  const [announced, setAnnounced] = createSignal('');
  const seen = { review: 0, commit: 0 };
  const log = (call: string) => setCalls((current) => [...current, call]);
  // A lost answer carries no merge code; the dialog reads it as unanswered.
  const dropped = (kind: 'review' | 'commit') =>
    drops.includes(kind) && ++seen[kind] === 1;

  const commands: MergeCommands = {
    async review({ survivorId, sourceIds, keepPeople = [] }) {
      if (refuse) {
        log(`review:${refuse}`);
        return { ok: false, refusal: { code: refuse } };
      }
      if (dropped('review')) {
        log('review:dropped');
        return { ok: false, refusal: { code: 'merge_unconfirmed' } };
      }
      log(keepPeople.length > 0 ? `review:ok:keep=${keepPeople}` : 'review:ok');
      return { ok: true, value: reviewOf(survivorId, sourceIds, keepPeople) };
    },
    async commit(
      { survivorId, sourceIds, requestKey, people = [] },
      onHeld
    ): Promise<MergeAnswer<{ survivorId: string; mergedIds: string[] }>> {
      for (const merge of people)
        log(
          `commit:people:${merge.survivorId}<-${merge.sourceIds.join(',')}:${merge.sharingRules}`
        );
      if (!navigator.onLine) {
        log('commit:held');
        onHeld?.();
        await online();
      } else if (holdOnline) {
        log('commit:held-online');
        onHeld?.();
        await released();
      }
      if (dropped('commit')) {
        log(`commit:dropped:${requestKey.slice(0, 8)}`);
        return { ok: false, refusal: { code: 'merge_unconfirmed' } };
      }
      if (commitRefuse) {
        log(`commit:${commitRefuse}`);
        return { ok: false, refusal: { code: commitRefuse } };
      }
      log(`commit:ok:${requestKey.slice(0, 8)}`);
      return { ok: true, value: { survivorId, mergedIds: sourceIds } };
    },
  };

  // Restoring an archived person files them back with their company, so the
  // next review merges them; `restoreFails=1` refuses it.
  const restore = {
    isPending: false,
    mutate: () => {},
    async mutateAsync({
      contactId,
      hidden,
    }: {
      contactId: string;
      hidden: boolean;
    }) {
      if (restoreFails) {
        log(`restore:failed:${contactId}`);
        throw new Error('restore refused');
      }
      log(`restore:${contactId}:${hidden ? 'hide' : 'show'}`);
      for (const person of SHARED.flat())
        if (person.contactId === contactId) person.archived = hidden;
    },
  };

  const unused = (): never => {
    throw new Error('not used by the merge review fixture');
  };
  const base: Partial<CrmContext> = {
    createMergeCommands: () => commands,
    hideContact: () => restore,
    // Values here are plain text.
    createPropertyValueLabel: () => (_property, value) =>
      typeof value === 'string' ? value : undefined,
  };
  const context = new Proxy(base, {
    get: (target, key) =>
      key in target ? target[key as keyof CrmContext] : unused,
  }) as CrmContext;

  return (
    <CrmProvider value={context}>
      <main class="flex h-dvh flex-col gap-2 bg-panel p-4 text-ink">
        <button type="button" onClick={() => setOpen(true)}>
          Open merge
        </button>
        <ol aria-label="Merge calls">
          <For each={calls()}>{(call) => <li>{call}</li>}</For>
        </ol>
        <p aria-label="Merged">{merged()}</p>
        <p aria-label="Announced">{announced()}</p>
        <ul aria-label="Records">
          <For each={RECORDS[recordType]}>
            {(record) => (
              <li tabIndex={-1} data-record-row={record.id}>
                {record.name}
              </li>
            )}
          </For>
        </ul>
      </main>
      <ToastRegion />
      <MergeDialog
        open={open()}
        onOpenChange={setOpen}
        recordType={recordType}
        records={RECORDS[recordType]}
        onMerged={({ survivor, merged: gone }) => {
          setMerged(
            `${gone.map(mergeName).join(', ')} into ${mergeName(survivor)}`
          );
          setAnnounced(mergedNotice(recordType, survivor, gone).subtext);
        }}
        onClosedMergeFailed={(message) => toast.failure(message)}
        returnFocus={returnFocus}
      />
    </CrmProvider>
  );
}

render(Fixture, document.getElementById('root')!);
