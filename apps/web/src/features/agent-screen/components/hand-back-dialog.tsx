import { t } from '@app/lib/i18n';
import { Button } from '@ui/components/Button';
import { Dialog } from '@ui/components/Dialog';

/** Confirm returning control of the computer to its agent. A drawer on phones. */
export function HandBackDialog(props: {
  open: boolean;
  agentName: string;
  onHandBack: () => void;
  onClose: () => void;
}) {
  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    props.onHandBack();
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => !open && props.onClose()}
      class="w-[min(420px,94vw)]"
    >
      <form class="flex flex-col gap-3 p-4" onSubmit={submit}>
        <h2 class="text-sm font-semibold text-ink">
          {t('agentScreen.handBackTitle', { name: props.agentName })}
        </h2>
        <p class="text-sm text-ink-muted">
          {t('agentScreen.handBackDescription', { name: props.agentName })}
        </p>
        <div class="flex justify-end gap-2">
          <Button
            size="sm"
            variant="ghost"
            type="button"
            onClick={props.onClose}
          >
            {t('agentScreen.cancel')}
          </Button>
          <Button size="sm" variant="primary" type="submit">
            {t('agentScreen.handBack')}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
