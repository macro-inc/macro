import { t } from '@app/lib/i18n';
import { ActionDialogShell, Button, Dialog } from '@ui';
import { Show } from 'solid-js';

/**
 * Leaving with unsaved status changes: Keep editing, Discard, Save. Escape and
 * the scrim keep editing, except while saving. On a phone `Dialog` is a
 * bottom drawer.
 */
export function StatusLeaveDialog(props: {
  open: boolean;
  saving: boolean;
  error?: string;
  onKeepEditing: () => void;
  onDiscard: () => void;
  onSave: () => void;
}) {
  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => !open && props.onKeepEditing()}
      onEscapeKeyDown={(event) => props.saving && event.preventDefault()}
      position="center"
      visibleScrim
      class="w-[min(28rem,calc(100vw-32px))]"
    >
      <ActionDialogShell>
        <ActionDialogShell.Body>
          <ActionDialogShell.Header>
            <ActionDialogShell.Title>
              {t('settingsTasks.leaveTitle')}
            </ActionDialogShell.Title>
            <ActionDialogShell.Description>
              {t('settingsTasks.leaveBody')}
            </ActionDialogShell.Description>
          </ActionDialogShell.Header>
          <Show when={props.error}>
            <p role="alert" class="mt-4 text-sm text-failure">
              {props.error}
            </p>
          </Show>
        </ActionDialogShell.Body>
        <ActionDialogShell.Footer>
          <Button
            type="button"
            variant="ghost"
            disabled={props.saving}
            onClick={() => props.onKeepEditing()}
          >
            {t('settingsTasks.keepEditing')}
          </Button>
          <Button
            type="button"
            variant="ghost"
            disabled={props.saving}
            onClick={() => props.onDiscard()}
          >
            {t('settingsTasks.discard')}
          </Button>
          <Button
            type="button"
            variant="primary"
            disabled={props.saving}
            loading={props.saving}
            onClick={() => props.onSave()}
          >
            {t('settingsTasks.save')}
          </Button>
        </ActionDialogShell.Footer>
      </ActionDialogShell>
    </Dialog>
  );
}
