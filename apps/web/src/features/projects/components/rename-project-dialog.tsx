import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { RENAME_FIELD_ATTRIBUTE } from '@entity/utils/rename-field-focus';
import { ActionDialogShell, Button, Dialog, TextField } from '@ui';
import { createSignal, Show } from 'solid-js';

/** Renames one project; stays open with the error when the save fails. */
export function RenameProjectDialog(props: {
  name: string;
  onOpenChange(open: boolean): void;
  onRename(name: string): Promise<void>;
  onCloseAutoFocus?(event: Event): void;
}) {
  const [value, setValue] = createSignal(props.name);
  const [pending, setPending] = createSignal(false);
  const [failed, setFailed] = createSignal(false);
  const name = () => value().trim();
  const canSubmit = () =>
    !pending() && name().length > 0 && name() !== props.name.trim();

  const submit = async (event: SubmitEvent) => {
    event.preventDefault();
    if (!canSubmit()) return;
    setPending(true);
    setFailed(false);
    try {
      await props.onRename(name());
      props.onOpenChange(false);
    } catch (error) {
      console.error('Failed to rename project', error);
      setFailed(true);
    } finally {
      setPending(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!pending()) props.onOpenChange(open);
      }}
      onCloseAutoFocus={props.onCloseAutoFocus}
      position="center"
      class="w-110"
      visibleScrim
    >
      <ActionDialogShell>
        <form
          class="flex min-h-0 flex-col"
          aria-busy={pending()}
          onSubmit={(event) => fireAndForget(submit(event), 'projects')}
        >
          <ActionDialogShell.Body>
            <ActionDialogShell.Header>
              <ActionDialogShell.Title>
                {t('tasksView.renameProject')}
              </ActionDialogShell.Title>
            </ActionDialogShell.Header>
            <TextField value={value()} onChange={setValue}>
              <TextField.Label>
                {t('tasksView.renameProjectName')}
              </TextField.Label>
              <TextField.Input
                {...{ [RENAME_FIELD_ATTRIBUTE]: '' }}
                placeholder={t('tasksView.projectName')}
                readOnly={pending()}
                onFocus={(event) => event.currentTarget.select()}
              />
            </TextField>
            <Show when={failed()}>
              <p role="alert" class="text-sm text-failure">
                {t('tasksView.renameProjectFailed')}
              </p>
            </Show>
          </ActionDialogShell.Body>
          <ActionDialogShell.Footer>
            <Button
              type="button"
              variant="ghost"
              disabled={pending()}
              onClick={() => props.onOpenChange(false)}
            >
              {t('common.cancel')}
            </Button>
            <Button type="submit" variant="primary" disabled={!canSubmit()}>
              {pending() ? t('tasksView.savingName') : t('tasksView.saveName')}
            </Button>
          </ActionDialogShell.Footer>
        </form>
      </ActionDialogShell>
    </Dialog>
  );
}
