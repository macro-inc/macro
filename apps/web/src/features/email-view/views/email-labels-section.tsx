import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableEmailLabelManagement } from '@core/constant/featureFlags';
import { useEmailLinksContext } from '@core/context/emailLinks';
import { useEmailInboxLabels } from '@queries/email/label-names';
import {
  EMAIL_LABELS_SECTION_ID,
  EmailSidebarLabels,
} from '../components/EmailSidebarLabels';
import { useEmailLabelsDialog } from '../email-labels';
import { useEmailView } from '../email-view-context';

/**
 * The Labels section of the Mail sidebar: the labels people made in the inboxes
 * the account picker shows, each inbox's as a tree, grouped by inbox when it
 * shows several. A label opens All mail filtered to it; Manage labels stays
 * available for connected inboxes with an empty catalog.
 */
export function EmailLabelsSection(props: { onNavigate?: () => void }) {
  const {
    state,
    openLabel,
    activeLabelIds,
    isSidebarSectionOpen,
    setSidebarSectionOpen,
  } = useEmailView();
  const labels = useEmailInboxLabels();
  const { links } = useEmailLinksContext();
  const manager = useEmailLabelsDialog();
  const management = useFeatureFlag(enableEmailLabelManagement);
  return (
    <EmailSidebarLabels
      labels={labels().filter(
        (label) => !state.inboxIds || state.inboxIds.includes(label.linkId)
      )}
      grouped={(state.inboxIds?.length ?? links().length) > 1}
      inboxOf={(linkId) => links().find((link) => link.id === linkId)}
      activeIds={activeLabelIds()}
      onSelect={(id) => {
        openLabel(id);
        props.onNavigate?.();
      }}
      open={isSidebarSectionOpen(EMAIL_LABELS_SECTION_ID)}
      onOpenChange={(open) =>
        setSidebarSectionOpen(EMAIL_LABELS_SECTION_ID, open)
      }
      onManage={
        management().enabled && links().length > 0
          ? () => manager.open({ linkId: state.inboxIds?.[0] })
          : undefined
      }
    />
  );
}
