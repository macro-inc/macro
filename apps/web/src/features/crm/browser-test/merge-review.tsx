import '@app/index.css';
import { toast } from '@core/component/Toast/Toast';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { applyTheme } from '../../theme/utils/themeUtils';
import { type CrmContext, CrmProvider } from '../context/crm-context';
import type {
  MergeAnswer,
  MergeCandidate,
  MergeCommands,
  MergeRecordType,
  MergeReview,
} from '../core/merge';
import { MergeDialog } from '../views/merge-dialog';

// The real merge dialog over scripted answers, with made-up companies and
// people. `drop=review,commit` loses the first answer of each, as a dropped
// connection does (no merge code comes back); `refuse=<code>` refuses every
// review with that server code. A commit made offline waits for the
// connection, as the app's mutation queue holds it, then answers, refused
// with `commitRefuse=<code>` when given. `holdOnline=1` holds a commit made
// online too, as the queue does during a cache owner handoff, until the page
// gets a `release-held` event.
const params = new URLSearchParams(location.search);
applyTheme(params.get('theme') === 'dark' ? 'Macro Dark' : 'Macro Light');
document.documentElement.dataset.touchDevice = String(isTouchDevice());
const recordType: MergeRecordType =
  params.get('kind') === 'contact' ? 'contact' : 'company';
const drops = (params.get('drop') ?? '').split(',');
const refuse = params.get('refuse');
const commitRefuse = params.get('commitRefuse');
const holdOnline = params.get('holdOnline') === '1';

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
      name: 'Imani O.',
      identifiers: ['imani.o@home.example'],
      company: null,
    },
  ],
};

function reviewOf(survivorId: string, sourceIds: string[]): MergeReview {
  const named = (id: string) =>
    RECORDS[recordType].find((record) => record.id === id)!;
  return {
    revision: 'r1',
    survivor: { id: survivorId, name: named(survivorId).name },
    sources: sourceIds.map((id) => ({ id, name: named(id).name })),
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
    conflicts: [],
    emailSync: { survivorSyncs: true, keptOut: [] },
    sharingRules: { teammates: 1, keepFits: true },
    blocked: null,
  };
}

function Fixture() {
  const [open, setOpen] = createSignal(true);
  const [calls, setCalls] = createSignal<string[]>([]);
  const [merged, setMerged] = createSignal('');
  const seen = { review: 0, commit: 0 };
  const log = (call: string) => setCalls((current) => [...current, call]);
  // A lost answer carries no merge code; the dialog reads it as unanswered.
  const dropped = (kind: 'review' | 'commit') =>
    drops.includes(kind) && ++seen[kind] === 1;

  const commands: MergeCommands = {
    async review({ survivorId, sourceIds }) {
      if (refuse) {
        log(`review:${refuse}`);
        return { ok: false, refusal: { code: refuse } };
      }
      if (dropped('review')) {
        log('review:dropped');
        return { ok: false, refusal: { code: 'merge_unconfirmed' } };
      }
      log('review:ok');
      return { ok: true, value: reviewOf(survivorId, sourceIds) };
    },
    async commit(
      { survivorId, sourceIds, requestKey },
      onHeld
    ): Promise<MergeAnswer<{ survivorId: string; mergedIds: string[] }>> {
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

  const unused = (): never => {
    throw new Error('not used by the merge review fixture');
  };
  const base: Partial<CrmContext> = {
    createMergeCommands: () => commands,
    createPropertyValueLabel: () => () => undefined,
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
        onMerged={({ survivor, merged: gone }) =>
          setMerged(
            `${gone.map((record) => record.name).join(', ')} into ${survivor.name}`
          )
        }
        onClosedMergeFailed={(message) => toast.failure(message)}
        returnFocus={returnFocus}
      />
    </CrmProvider>
  );
}

render(Fixture, document.getElementById('root')!);
