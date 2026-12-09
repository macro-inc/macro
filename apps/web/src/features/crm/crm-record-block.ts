import { t } from '@app/lib/i18n';
import { createSearchParams } from '@app/lib/split-router';
import { useEntryState } from '@components/app/split-layout/entry-state';
import type {
  SplitContent,
  SplitHandle,
} from '@components/app/split-layout/layoutManager';
import type { ParamsState } from '@core/component/ParamsProvider';
import { COMMENT_LINK_PARAM } from '@core/messages/comment-link';
import { createEffect, on, untrack } from 'solid-js';
import { z } from 'zod';
import {
  COMPANY_SECTIONS,
  CONTACT_SECTIONS,
  type CompanySection,
  type ContactSection,
  type CrmMergeSurvivor,
  type CrmRecordSection,
} from './core/record';
import { crmListContent } from './crm-hosted-content';
import { crmRecordSearch } from './crm-route';

/** What a record block is sent when it opens: the Discussion message to show. */
export type CrmRecordBlockProps = { [COMMENT_LINK_PARAM]?: string };

/** The section a link opens a record's own page on; the page reads it once. */
export const crmRecordSectionSearch = {
  namespace: 'crm-section',
  schema: z.object({ section: z.string() }),
  defaults: { section: '' },
};

/** The entry state a record block keeps its open section under. */
export function crmRecordSectionKey(record: CrmMergeSurvivor): string {
  return `crm.recordSection:${record.type}:${record.id}`;
}

/**
 * A record block showing the record a merged one went into, on the section
 * and Discussion message the merged one's page was showing.
 */
export function mergedRecordBlockContent(
  survivor: CrmMergeSurvivor,
  shown: { section: CrmRecordSection; commentId: string | undefined }
): SplitContent {
  const props: CrmRecordBlockProps | undefined = shown.commentId
    ? { [COMMENT_LINK_PARAM]: shown.commentId }
    : undefined;
  return {
    type: survivor.type,
    id: survivor.id,
    state: { [crmRecordSectionKey(survivor)]: shown.section },
    ...(props && { params: props }),
  };
}

type RecordSection<T extends CrmMergeSurvivor['type']> = T extends 'company'
  ? CompanySection
  : ContactSection;

/**
 * The section a record's own page shows, kept with its history entry. A link
 * that names a section, as a Customers record URL does when a phone opens it
 * on the record's page, opens on it once and then leaves the URL.
 */
export function createRecordSection<
  T extends CrmMergeSurvivor['type'],
>(record: { type: T; id: string }) {
  const sections: readonly string[] =
    record.type === 'company' ? COMPANY_SECTIONS : CONTACT_SECTIONS;
  const [link, setLink] = createSearchParams(crmRecordSectionSearch);
  const linked = untrack(() => link.section);
  const [section, setSection] = useEntryState<RecordSection<T>>(
    crmRecordSectionKey(record),
    { default: 'overview' as RecordSection<T> }
  );
  if (linked) {
    // A section this record type lacks opens Overview, not a restored one.
    setSection(() =>
      sections.includes(linked)
        ? (linked as RecordSection<T>)
        : ('overview' as RecordSection<T>)
    );
    setLink({ section: '' }, { history: 'replace' });
  }
  return [section, setSection] as const;
}

/**
 * Shows a record page's Discussion at the message it was opened on: the one
 * an in-place open handed it (`sent`), and each one a link names. A phone
 * opens a Customers record link on the record's page with the link's search,
 * where, as in Customers, every new `seek` scrolls to the message again.
 * A message asked for once the page is open brings it back to Overview, the
 * section that holds the Discussion; the returned `show` is how other
 * requests ask. The page opens on the section it was given or left on.
 */
export function followRecordCommentLink(
  params: ParamsState,
  sent: string | undefined,
  showDiscussion: () => void
) {
  const [link] = createSearchParams(crmRecordSearch);
  if (sent && untrack(() => link.commentId) !== sent)
    params.navigate({ [COMMENT_LINK_PARAM]: sent });
  const show = (commentId: string) => {
    showDiscussion();
    params.navigate({ [COMMENT_LINK_PARAM]: commentId });
  };
  createEffect(
    on(
      () => link.commentId && `${link.commentId}:${link.seek}`,
      (request, previous) => {
        if (!request) return;
        const commentId = untrack(() => link.commentId);
        if (previous === undefined)
          params.navigate({ [COMMENT_LINK_PARAM]: commentId });
        else show(commentId);
      }
    )
  );
  return show;
}

/**
 * A record page's `goToLocationFromParams`: a Discussion message opens through
 * `show`, so the page comes back to Overview; anything else sets its params.
 */
export function recordLocationOpener(
  params: ParamsState,
  show: (commentId: string) => void
) {
  return (next: Record<string, string>) => {
    const commentId = next[COMMENT_LINK_PARAM];
    if (commentId) show(commentId);
    else params.navigate(next);
  };
}

export type RecordBackHandle = Pick<
  SplitHandle,
  'canGoBack' | 'goBack' | 'replace'
>;

/**
 * Back navigation for a standalone record page (e.g. phone record layout):
 * steps back in split history when available, otherwise replaces the
 * unavailable record entry with Companies or People.
 */
export function createRecordBackAction(
  handle: RecordBackHandle,
  record: CrmMergeSurvivor['type']
) {
  const fallbackKey =
    record === 'company'
      ? 'crmRecord.backToCompanies'
      : 'crmRecord.backToPeople';
  return {
    label: () => (handle.canGoBack() ? t('crmRecord.goBack') : t(fallbackKey)),
    goBack: () => {
      if (handle.canGoBack()) {
        handle.goBack();
        return;
      }
      handle.replace({
        next: crmListContent(record),
        mergeHistory: true,
      });
    },
  };
}
