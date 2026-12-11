import { t } from '@app/lib/i18n';
import { useOptionalSplitRouter } from '@app/lib/split-router/solid/context';
import { EntityIcon } from '@core/component/EntityIcon';
import { ItemPreview } from '@core/component/ItemPreview';
import { Skeleton } from '@ui/components/Skeleton';
import { type Accessor, For, Match, Show, Suspense, Switch } from 'solid-js';
import { DeletionSummary, deletionTitle } from './components/record-deletion';
import {
  type DeletedRecords,
  type DeletionPreview,
  type TrashRecord,
  trashRecordNames,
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
  /** What deleted records were called, which their live previews no longer show. */
  deleted?: DeletedNames;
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
              <RecordChip
                record={record}
                name={props.deleted?.names()?.get(record.id)}
                loading={props.deleted?.loading() ?? false}
              />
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

function RecordChip(props: {
  record: TrashRecord;
  name?: string;
  loading: boolean;
}) {
  const loadingChip = () => (
    <Skeleton.Chip label={t('crm.deletionReviewLoadingRecord')} />
  );
  return (
    <Switch
      fallback={
        <Suspense fallback={loadingChip()}>
          <ItemPreview
            class="inline-flex max-w-full align-middle ring-0"
            id={props.record.id}
            type={
              props.record.type === 'company' ? 'crm_company' : 'crm_contact'
            }
          />
        </Suspense>
      }
    >
      <Match when={props.name}>
        {(name) => (
          <span class="inline-flex h-6 max-w-full items-center gap-2 rounded-md border border-edge-muted/50 px-2 align-middle text-sm text-ink-muted">
            <span class="flex size-3.5 shrink-0 items-center">
              <EntityIcon
                targetType={
                  props.record.type === 'company' ? 'crm_company' : 'contact'
                }
                size="fill"
              />
            </span>
            <span class="min-w-0 truncate">{name()}</span>
          </span>
        )}
      </Match>
      <Match when={props.loading}>{loadingChip()}</Match>
    </Switch>
  );
}

/** What a deletion's records were called, read from its Trash entry. */
export type DeletedNames = {
  names: Accessor<ReadonlyMap<string, string> | undefined>;
  loading: Accessor<boolean>;
};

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
    /** What the records of a deletion in the Trash were called. */
    deletedNames(removalId: Accessor<string | undefined>): DeletedNames {
      const detail = deletion.source.createTrashRemoval(() =>
        deletion.availability() === 'on' ? removalId() : undefined
      );
      return {
        names: () =>
          detail.isSuccess && detail.data
            ? trashRecordNames(detail.data)
            : undefined,
        loading: () => detail.isLoading,
      };
    },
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
