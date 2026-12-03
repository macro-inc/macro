import { t } from '@app/lib/i18n';
import { ConfirmDialog } from '@ui/components/ConfirmDialog';

/**
 * Asks a participant who just joined whether to publish their media into a
 * call that is recorded and transcribed. Dismissing it is the listen-only
 * choice, so Leave and the rest of the call stay one step away.
 */
export function RecordingConsentNotice(props: {
  open: boolean;
  onConsent: () => void;
  onDecline: () => void;
}) {
  return (
    <ConfirmDialog
      open={props.open}
      onOpenChange={(open) => {
        if (!open) props.onDecline();
      }}
      onConfirm={props.onConsent}
      title={t('calls.recordingNoticeTitle')}
      body={t('calls.recordingNoticeBody')}
      onOpenAutoFocus={(event) => {
        // The notice takes focus itself, not a choice: Space held for
        // push-to-talk, or pressed next, must never answer it.
        event.preventDefault();
        if (event.currentTarget instanceof HTMLElement)
          event.currentTarget.focus();
      }}
      confirmLabel={t('calls.agree')}
      cancelLabel={t('calls.stayMuted')}
    />
  );
}
