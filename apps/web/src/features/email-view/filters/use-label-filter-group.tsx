import type { ListFilterGroup } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { useEmailLinksContext } from '@core/context/emailLinks';
import { LabelIcon } from '@property/tags/LabelPill';
import { useEmailInboxLabels } from '@queries/email/label-names';
import { type Accessor, createMemo } from 'solid-js';
import { InboxAvatar } from '../components/InboxAvatar';
import { LABEL_FACET_ID } from './email-label-facet';

export type LabelFilterGroup = ListFilterGroup<typeof LABEL_FACET_ID, string>;

/**
 * The Labels group of Mail's filter menu: the labels people made, by their
 * whole names, each inbox's together. With labels in several inboxes, each
 * shows its inbox's avatar, so same-named labels stay apart. Undefined while
 * there are none.
 */
export function useLabelFilterGroup(): Accessor<LabelFilterGroup | undefined> {
  const labels = useEmailInboxLabels();
  const { links } = useEmailLinksContext();
  const inboxOf = (linkId: string) =>
    links().find((link) => link.id === linkId);

  return createMemo((): LabelFilterGroup | undefined => {
    const all = labels();
    if (all.length === 0) return undefined;
    const several = new Set(all.map((label) => label.linkId)).size > 1;
    return {
      id: LABEL_FACET_ID,
      label: t('emailViews.labels'),
      searchPlaceholder: t('emailViews.labelsPlaceholder'),
      preserveOrder: true,
      options: all.map((label) => {
        const inbox = () => inboxOf(label.linkId);
        return {
          id: label.id,
          label: label.fullName,
          icon: several
            ? () => (
                <InboxAvatar
                  address={inbox()?.email_address ?? ''}
                  photoUrl={inbox()?.photo_url}
                />
              )
            : () => <LabelIcon class="size-4" />,
        };
      }),
    };
  });
}
