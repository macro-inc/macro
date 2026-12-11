import { t } from '@app/lib/i18n';
import { useOptionalSplitRouter } from '@app/lib/split-router/solid/context';
import { ItemPreview } from '@core/component/ItemPreview';
import { Skeleton } from '@ui/components/Skeleton';
import { For, Show, Suspense } from 'solid-js';
import { DeletionSummary, deletionTitle } from './components/record-deletion';
import type {
  DeletedRecords,
  DeletionPreview,
  TrashRecord,
} from './core/mailbox-removal';
import { leaveDeletedRecords } from './leave-deleted-records';
import { leaveDeletion } from './primitives/record-deletion';
import { useCrmRecordDeletion } from './record-adapter';

/** The named records an agent's deletion card lists before "and N more". */
const LISTED_RECORDS = 10;

/** The card's heading, worded as Delete's confirmation over the named records. */
export function crmDeletionReviewTitle(records: TrashRecord[]) {
  return deletionTitle({ records });
}

/**
 * What an agent asks to delete, in its review card: the companies and
 * people it names, then the counts and mail-block choice Delete asks with.
 */
export function CrmDeletionReviewSummary(props: {
  preview: DeletionPreview;
  block: boolean;
  onBlockChange: (block: boolean) => void;
  blockLocked: boolean;
}) {
  const listed = () => props.preview.records.slice(0, LISTED_RECORDS);
  const more = () => props.preview.records.length - listed().length;
  return (
    <div class="flex min-w-0 flex-col gap-2 text-sm">
      <ul
        class="flex min-w-0 flex-wrap items-center gap-1"
        aria-label={t('crm.deletionReviewRecords')}
      >
        <For each={listed()}>
          {(record) => (
            <li class="min-w-0">
              <RecordChip record={record} />
            </li>
          )}
        </For>
        <Show when={more() > 0}>
          <li class="text-ink-muted">
            {t('crm.deletionReviewMore', { count: more() })}
          </li>
        </Show>
      </ul>
      <DeletionSummary
        preview={props.preview}
        block={props.block}
        onBlockChange={props.onBlockChange}
        blockLocked={props.blockLocked}
      />
    </div>
  );
}

function RecordChip(props: { record: TrashRecord }) {
  return (
    <Suspense
      fallback={<Skeleton.Chip label={t('crm.deletionReviewLoadingRecord')} />}
    >
      <ItemPreview
        class="inline-flex max-w-full align-middle ring-0"
        id={props.record.id}
        type={props.record.type === 'company' ? 'crm_company' : 'crm_contact'}
      />
    </Suspense>
  );
}

/**
 * Whether deleting is on for the user, and what follows a deletion they
 * approved in an agent's card: as after Delete, every page showing what went
 * leaves, then what it changed is read again.
 */
export function useCrmDeletionReview() {
  const deletion = useCrmRecordDeletion();
  const router = useOptionalSplitRouter();
  return {
    availability: deletion.availability,
    deleted: (deleted: DeletedRecords) =>
      leaveDeletion(
        {
          removalId: null,
          companies: deleted.companies.length,
          contacts: deleted.contacts.length,
          deleted,
          refresh: () => deletion.source.refreshAfterDeletion(deleted),
        },
        async (gone) => {
          if (router) await leaveDeletedRecords(router, gone);
        }
      ),
  };
}
