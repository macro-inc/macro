import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  Button,
  Dialog,
  type ManagedDialogProps,
  openDialog,
  Surface,
} from '@ui';
import { createSignal, Match, Show, Switch } from 'solid-js';
import { useRefreshActions, useRefreshPreview } from '../queries/refresh';

type ApproveRefreshProps = { documentId: string; name: string };

/**
 * Before the owner lets pages run a routine: which routine, how often at
 * most, the apps it calls, whether it costs a model call per run, and that
 * it runs as them.
 */
function ApproveRefreshDialog(props: ApproveRefreshProps & ManagedDialogProps) {
  const preview = useRefreshPreview(
    () => props.documentId,
    () => props.name
  );
  const actions = useRefreshActions(() => props.documentId);
  const [failed, setFailed] = createSignal(false);

  const approve = async () => {
    if (!preview.isSuccess) return;
    setFailed(false);
    try {
      await actions.approve.mutateAsync({
        name: props.name,
        routineId: preview.data.routineId,
        gapSeconds: preview.data.gapSeconds,
      });
      props.onOpenChange(false);
    } catch {
      setFailed(true);
    }
  };

  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <Surface
        depth={2}
        class="flex max-h-[75dvh] w-[480px] max-w-full flex-col gap-4 overflow-y-auto rounded-xl bg-dialog p-4 text-sm text-ink"
      >
        <Dialog.Title class="text-base font-medium">
          {t('artifactAccess.approveRefreshTitle', { name: props.name })}
        </Dialog.Title>
        <Switch>
          <Match when={preview.isError}>
            <p role="alert" class="text-failure-ink">
              {t('artifactAccess.refreshPreviewFailed')}
            </p>
          </Match>
          <Match when={preview.isSuccess && preview.data}>
            {(data) => (
              <section class="flex flex-col gap-2">
                <p>
                  {t('artifactAccess.approveRefreshBody', {
                    routine: data().routineName,
                    count: Math.max(1, Math.round(data().gapSeconds / 60)),
                  })}
                </p>
                <p class="text-ink-muted">
                  <Show
                    when={data().apps.length > 0}
                    fallback={t('artifactAccess.approveRefreshNoApps')}
                  >
                    {t('artifactAccess.approveRefreshApps', {
                      apps: data().apps.join(', '),
                    })}
                  </Show>
                </p>
                <Show when={data().hasAgentStep}>
                  <p class="text-ink-muted">
                    {t('artifactAccess.approveRefreshAgentStep')}
                  </p>
                </Show>
                <Show when={!data().enabled}>
                  <p class="text-ink-muted">
                    {t('artifactAccess.approveRefreshPaused')}
                  </p>
                </Show>
                <p class="text-ink-muted">
                  {t('artifactAccess.approveRefreshDatabase')}
                </p>
              </section>
            )}
          </Match>
        </Switch>
        <Show when={failed()}>
          <p role="alert" class="text-failure-ink">
            {t('artifactAccess.actionFailed')}
          </p>
        </Show>
        <div class="flex justify-end gap-2">
          <Button variant="ghost" onClick={() => props.onOpenChange(false)}>
            {t('artifactAccess.cancel')}
          </Button>
          <Button
            disabled={!preview.isSuccess || actions.approve.isPending}
            onClick={() => fireAndForget(approve(), 'artifact-refresh')}
          >
            {t('artifactAccess.approveRefreshAction')}
          </Button>
        </div>
      </Surface>
    </Dialog>
  );
}

/** Open the approval dialog for one of the artifact's refreshes. */
export function openApproveRefresh(props: ApproveRefreshProps) {
  return openDialog(ApproveRefreshDialog, props, {
    key: `artifact-refresh:${props.documentId}:${props.name}`,
  });
}
