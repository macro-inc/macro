import { t } from '@app/lib/i18n';
import { ConfirmDialog } from '@ui/components/ConfirmDialog';

/**
 * Tells someone who just joined that the call's owner records it. Closing it
 * any other way keeps them in the call; only Leave call leaves.
 */
export function RecordingNotice(props: {
  open: boolean;
  onContinue: () => void;
  onLeave: () => void;
}) {
  return (
    <ConfirmDialog
      open={props.open}
      onOpenChange={(open) => {
        if (!open) props.onContinue();
      }}
      onConfirm={props.onLeave}
      title={t('calls.recordingNoticeTitle')}
      body={t('calls.recordingNoticeBody')}
      cancelLabel={t('calls.recordingNoticeContinue')}
      confirmLabel={t('calls.recordingNoticeLeave')}
      tone="danger"
    />
  );
}
