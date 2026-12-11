import { t } from '@app/lib/i18n';
import { Checkbox } from '@ui';
import { Show } from 'solid-js';
import {
  type DeletionPreview,
  type DeletionTarget,
  type RemovalRefusal,
  removalRecords,
  type TrashRecord,
} from '../core/mailbox-removal';

const named = (records: TrashRecord[], type: TrashRecord['type']) =>
  records.filter((record) => record.type === type).length;

export function deletionTitle(target: DeletionTarget) {
  if (target.records.length === 1 && target.name)
    return t('crm.deletionTitleOne', { name: target.name });
  return t('crm.deletionTitle', {
    records: removalRecords(
      named(target.records, 'company'),
      named(target.records, 'contact')
    ),
  });
}

/** Why a deletion of `count` records didn't happen. */
export function deletionRefusalMessage(refusal: RemovalRefusal, count: number) {
  if (refusal === 'permission' || refusal === 'deletion_permission')
    return t('crm.deletionPermission');
  if (refusal === 'too_large') return t('crm.deletionTooLarge');
  if (refusal === 'unavailable') return t('crm.deletionUnavailable', { count });
  return t('crm.deletionFailed');
}

function blockLabel(domains: string[]) {
  const [first, ...rest] = domains;
  if (rest.length === 0) return t('crm.deletionBlockDomain', { domain: first });
  return t('crm.deletionBlockDomains', { domain: first, count: rest.length });
}

/**
 * What a deletion takes, as its preview counted: the people its companies
 * take, discussions, pipeline entries, and whether it blocks mail from the
 * companies' domains.
 */
export function DeletionSummary(props: {
  preview: DeletionPreview;
  block: boolean;
  onBlockChange: (block: boolean) => void;
  /** The counts changed since they were first shown. */
  changed?: boolean;
  /** The last Delete went unanswered. */
  unconfirmed?: boolean;
  /** The block choice can't change, as when retrying an unanswered Delete. */
  blockLocked?: boolean;
  failure?: string;
}) {
  const records = () => props.preview.records.length;
  // A company's domains are offered unless already blocked or a teammate's
  // mailbox uses them, so with none left there's nothing to say about it.
  const mailReturns = () =>
    props.preview.domains.length > 0
      ? !props.block
      : named(props.preview.records, 'contact') > 0;
  const companyPeople = () =>
    Math.max(
      0,
      props.preview.contacts - named(props.preview.records, 'contact')
    );
  return (
    <div class="flex flex-col gap-2">
      <Show when={props.changed}>
        <p role="status">{t('crm.deletionChanged')}</p>
      </Show>
      <p>{t('crm.deletionTrash', { count: records() })}</p>
      <Show when={companyPeople() > 0}>
        <p>{t('crm.deletionCompanyPeople', { count: companyPeople() })}</p>
      </Show>
      <Show when={props.preview.discussions > 0}>
        <p>
          {t('crm.deletionDiscussions', { count: props.preview.discussions })}
        </p>
      </Show>
      <Show when={props.preview.pipelines > 0}>
        <p>{t('crm.deletionPipelines', { count: props.preview.pipelines })}</p>
      </Show>
      <Show when={props.preview.domains.length > 0}>
        <Checkbox
          class="flex min-h-11 items-center gap-3"
          checked={props.block}
          disabled={props.blockLocked}
          onChange={(checked) => props.onBlockChange(checked)}
        >
          <Checkbox.Control />
          <Checkbox.Label class="min-w-0 flex-1 break-words">
            {blockLabel(props.preview.domains)}
          </Checkbox.Label>
        </Checkbox>
      </Show>
      <Show when={mailReturns()}>
        <p>{t('crm.deletionMailReturns', { count: records() })}</p>
      </Show>
      <Show when={props.unconfirmed}>
        <p role="alert" class="text-failure">
          {t('crm.deletionUnconfirmed')}
        </p>
      </Show>
      <Show when={props.failure}>
        {(failure) => (
          <p role="alert" class="text-failure">
            {failure()}
          </p>
        )}
      </Show>
    </div>
  );
}
