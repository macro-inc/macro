import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { ActionDialogShell, Button, Dialog, TextField } from '@ui';
import { createSignal, Show } from 'solid-js';

/** The server's limit on a report's reason. */
const MAX_REASON_LENGTH = 2000;

/**
 * Report a public page: a reason, sent to the owner's team admins, then a
 * thank-you. A sheet on phones, as every `Dialog` is.
 */
export function ReportDialog(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Sends the report; rejects when it wasn't sent. */
  onSend: (reason: string) => Promise<void>;
}) {
  const [reason, setReason] = createSignal('');
  const [sending, setSending] = createSignal(false);
  const [sent, setSent] = createSignal(false);
  const [failed, setFailed] = createSignal(false);

  const close = () => {
    props.onOpenChange(false);
    setReason('');
    setSent(false);
    setFailed(false);
  };

  const send = async () => {
    const text = reason().trim();
    if (!text || sending()) return;
    setSending(true);
    setFailed(false);
    try {
      await props.onSend(text);
      setSent(true);
    } catch {
      setFailed(true);
    } finally {
      setSending(false);
    }
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => !open && !sending() && close()}
      class="w-110"
    >
      <ActionDialogShell>
        <ActionDialogShell.Body>
          <ActionDialogShell.Header>
            <ActionDialogShell.Title>
              {t('artifacts.reportPage')}
            </ActionDialogShell.Title>
            <ActionDialogShell.Description>
              <Show
                when={sent()}
                fallback={t('artifacts.reportDescription')}
              >
                {t('artifacts.reportSent')}
              </Show>
            </ActionDialogShell.Description>
          </ActionDialogShell.Header>
          <Show when={!sent()}>
            <TextField
              value={reason()}
              onChange={setReason}
              disabled={sending()}
            >
              <TextField.Label>{t('artifacts.reportReason')}</TextField.Label>
              <TextField.TextArea rows={4} maxLength={MAX_REASON_LENGTH} />
            </TextField>
            <Show when={failed()}>
              <p role="status" class="text-sm text-failure-ink">
                {t('artifacts.reportFailed')}
              </p>
            </Show>
          </Show>
        </ActionDialogShell.Body>
        <ActionDialogShell.Footer>
          <Show
            when={!sent()}
            fallback={
              <Button variant="primary" onClick={close}>
                {t('common.close')}
              </Button>
            }
          >
            <Button variant="ghost" disabled={sending()} onClick={close}>
              {t('common.cancel')}
            </Button>
            <Button
              variant="primary"
              loading={sending()}
              disabled={!reason().trim()}
              onClick={() => fireAndForget(send(), 'artifact-report')}
            >
              {t('artifacts.reportSend')}
            </Button>
          </Show>
        </ActionDialogShell.Footer>
      </ActionDialogShell>
    </Dialog>
  );
}
