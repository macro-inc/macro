import { t } from '@app/lib/i18n';
import { ConfirmDialog } from '@ui/components/ConfirmDialog';
import { match } from 'ts-pattern';

/** What the owner is about to do to the call's recording. */
export type RecordingChange = 'stop' | 'resume' | 'start' | 'discard';

/**
 * Asks the call's owner to confirm stopping its recording, or resuming it:
 * either one changes what is recorded of everyone in the call.
 */
export function RecordingChangeDialog(props: {
  change: RecordingChange;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onConfirm: () => void;
  /** Where focus goes once it closes. */
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const copy = () =>
    match(props.change)
      .with('stop', () => ({
        title: t('calls.stopRecordingTitle'),
        body: t('calls.stopRecordingBody'),
        confirm: t('calls.stopRecording'),
        tone: 'danger' as const,
      }))
      .with('resume', () => ({
        title: t('calls.resumeRecordingTitle'),
        body: t('calls.resumeRecordingBody'),
        confirm: t('calls.resumeRecordingConfirm'),
        tone: 'default' as const,
      }))
      // Starting again after a delete, and the delete itself.
      .with('start', () => ({
        title: t('calls.startRecordingTitle'),
        body: t('calls.startRecordingBody'),
        confirm: t('calls.startRecordingConfirm'),
        tone: 'default' as const,
      }))
      .with('discard', () => ({
        title: t('calls.deleteRecordingTitle'),
        body: t('calls.deleteRecordingBody'),
        confirm: t('calls.deleteRecordingConfirm'),
        tone: 'danger' as const,
      }))
      .exhaustive();
  return (
    <ConfirmDialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      onConfirm={props.onConfirm}
      onCloseAutoFocus={props.onCloseAutoFocus}
      title={copy().title}
      body={copy().body}
      confirmLabel={copy().confirm}
      cancelLabel={t('common.cancel')}
      tone={copy().tone}
    />
  );
}
