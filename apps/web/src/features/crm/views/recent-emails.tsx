import { t } from '@app/lib/i18n';
import type { CrmCompanyEntity } from '@entity';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import { createMemo, createSignal, Show } from 'solid-js';
import type { ItemListSource } from '../context/crm-sources';
import {
  type CrmContact,
  contactArchived,
  contactEmails,
} from '../core/contact';
import { RecordItemList } from './record-item-list';
import { useCompanyEmailsQuery, useContactEmailsQuery } from './use-crm';

const PREVIEW_COUNT = 5;

function RecentEmails(props: {
  source: ItemListSource;
  /** Shown in place of the list for an archived record, whose mail isn't read. */
  archivedNote?: string;
  onViewAll?: () => void;
}) {
  const [expanded, setExpanded] = createSignal(true);
  const count = () => props.source.data?.entities.length ?? 0;
  const show = () =>
    !!props.archivedNote ||
    (props.source.isEnabled &&
      (props.source.isPending || props.source.isError || count() > 0));

  return (
    <Show when={show()}>
      <section
        class="flex flex-col gap-2"
        aria-label={t('crmRecord.recentEmails')}
      >
        <div class="flex items-center justify-between gap-3">
          <button
            type="button"
            class="flex min-w-0 items-center gap-1"
            aria-expanded={expanded()}
            onClick={() => setExpanded((open) => !open)}
          >
            {expanded() ? (
              <CaretDownIcon class="size-3" />
            ) : (
              <CaretRightIcon class="size-3" />
            )}
            <span class="text-xs">{t('crmRecord.recentEmails')}</span>
          </button>
          <Show when={props.onViewAll && count() > 0}>
            <button
              type="button"
              class="shrink-0 text-xs text-accent"
              onClick={() => props.onViewAll?.()}
            >
              {t('crmRecord.viewAll')}
            </button>
          </Show>
        </div>
        <Show when={expanded()}>
          <Show
            when={props.archivedNote}
            fallback={
              <RecordItemList source={props.source} limit={PREVIEW_COUNT} />
            }
          >
            {(note) => <p class="text-xs text-ink-muted">{note()}</p>}
          </Show>
        </Show>
      </section>
    </Show>
  );
}

/** The newest emails with one person, above the discussion. */
export function ContactRecentEmails(props: {
  contact?: CrmContact;
  onViewAll?: () => void;
}) {
  const archived = () => !!props.contact && contactArchived(props.contact);
  // The team's mail isn't served for an archived record, so it isn't read
  // until a restore.
  const emails = createMemo(
    () => (props.contact && !archived() ? contactEmails(props.contact) : []),
    [],
    { equals: (a, b) => a.join('\n') === b.join('\n') }
  );
  const source = useContactEmailsQuery(
    emails,
    () => 'team',
    () => 'all',
    PREVIEW_COUNT
  );
  return (
    <RecentEmails
      source={source}
      archivedNote={
        archived() ? t('crmRecord.emailsArchivedContact') : undefined
      }
      onViewAll={props.onViewAll}
    />
  );
}

/** The newest emails with a company, above the discussion. */
export function CompanyRecentEmails(props: {
  company?: CrmCompanyEntity;
  onViewAll?: () => void;
}) {
  const archived = () => !!props.company?.hidden;
  const domains = createMemo(
    () =>
      archived()
        ? []
        : (props.company?.domains.map((domain) => domain.domain) ?? []),
    [],
    { equals: (a, b) => a.join('\n') === b.join('\n') }
  );
  const source = useCompanyEmailsQuery(
    domains,
    () => 'team',
    () => 'all',
    PREVIEW_COUNT
  );
  return (
    <RecentEmails
      source={source}
      archivedNote={
        archived() ? t('crmRecord.emailsArchivedCompany') : undefined
      }
      onViewAll={props.onViewAll}
    />
  );
}
