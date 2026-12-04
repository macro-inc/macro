import { t } from '@app/lib/i18n';
import { ConfirmDialog } from '@ui/components/ConfirmDialog';

/**
 * Asks a participant in a call that is recorded and transcribed to join it,
 * agreeing to be recorded, or to disconnect. It is a choice they must make:
 * nothing dismisses it into the call without agreeing, so nobody stays in a
 * recorded call without having said yes.
 */
export function RecordingConsentNotice(props: {
  open: boolean;
  /** Leaving the call is under way: neither choice can be made again. */
  disconnecting: boolean;
  onJoin: () => void;
  onDisconnect: () => void;
}) {
  return (
    <ConfirmDialog
      open={props.open}
      dismissible={false}
      pending={props.disconnecting}
      pendingAction="cancel"
      onOpenChange={() => undefined}
      onConfirm={props.onJoin}
      onCancel={props.onDisconnect}
      title={t('calls.recordingNoticeTitle')}
      body={t('calls.recordingNoticeBody')}
      onOpenAutoFocus={(event) => {
        // The notice takes focus itself, not a choice: Space held for
        // push-to-talk, or pressed next, must never answer it.
        event.preventDefault();
        if (event.currentTarget instanceof HTMLElement)
          event.currentTarget.focus();
      }}
      confirmLabel={t('calls.recordingJoin')}
      cancelLabel={t('calls.recordingDisconnect')}
    />
  );
}
