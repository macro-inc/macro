import { t } from '@app/lib/i18n';
import { ConfirmDialog } from '@ui/components/ConfirmDialog';

/** Asks the call's owner to confirm stopping its recording for good. */
export function StopRecordingDialog(props: {
  open: boolean;
  pending: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => void;
}) {
  return (
    <ConfirmDialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      onConfirm={props.onConfirm}
      pending={props.pending}
      title={t('calls.stopRecordingTitle')}
      body={t('calls.stopRecordingBody')}
      confirmLabel={t('calls.stopRecording')}
      cancelLabel={t('common.cancel')}
      tone="danger"
    />
  );
}
