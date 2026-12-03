import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  ActionDialogShell,
  Button,
  Dialog,
  type ManagedDialogProps,
  openDialog,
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
    <Dialog open={props.open} onOpenChange={props.onOpenChange} class="w-110">
      <ActionDialogShell>
        <ActionDialogShell.Body>
          <ActionDialogShell.Header>
            <ActionDialogShell.Title>
              {t('artifactAccess.approveRefreshTitle', { name: props.name })}
            </ActionDialogShell.Title>
          </ActionDialogShell.Header>
          <Switch>
            <Match when={preview.isError}>
              <p role="alert" class="text-sm text-failure-ink">
                {t('artifactAccess.refreshPreviewFailed')}
              </p>
            </Match>
            <Match when={preview.isSuccess && preview.data}>
              {(data) => (
                <section class="flex flex-col gap-3 text-sm">
                  <p class="text-ink">
                    {t('artifactAccess.approveRefreshBody', {
                      routine: data().routineName,
                      count: Math.max(1, Math.round(data().gapSeconds / 60)),
                    })}
                  </p>
                  <ul class="flex flex-col gap-1.5 rounded-lg border border-edge-muted p-3 text-ink-muted">
                    <li>
                      <Show
                        when={data().apps.length > 0}
                        fallback={t('artifactAccess.approveRefreshNoApps')}
                      >
                        {t('artifactAccess.approveRefreshApps', {
                          apps: data().apps.join(', '),
                        })}
                      </Show>
                    </li>
                    <Show when={data().hasAgentStep}>
                      <li>{t('artifactAccess.approveRefreshAgentStep')}</li>
                    </Show>
                    <Show when={!data().enabled}>
                      <li>{t('artifactAccess.approveRefreshPaused')}</li>
                    </Show>
                    <li>{t('artifactAccess.approveRefreshDatabase')}</li>
                  </ul>
                </section>
              )}
            </Match>
          </Switch>
          <Show when={failed()}>
            <p role="alert" class="text-sm text-failure-ink">
              {t('artifactAccess.actionFailed')}
            </p>
          </Show>
        </ActionDialogShell.Body>
        <ActionDialogShell.Footer>
          <Button variant="ghost" onClick={() => props.onOpenChange(false)}>
            {t('artifactAccess.cancel')}
          </Button>
          <Button
            variant="primary"
            loading={actions.approve.isPending}
            disabled={!preview.isSuccess}
            onClick={() => fireAndForget(approve(), 'artifact-refresh')}
          >
            {t('artifactAccess.approveRefreshAction')}
          </Button>
        </ActionDialogShell.Footer>
      </ActionDialogShell>
    </Dialog>
  );
}

/** Open the approval dialog for one of the artifact's refreshes. */
export function openApproveRefresh(props: ApproveRefreshProps) {
  return openDialog(ApproveRefreshDialog, props, {
    key: `artifact-refresh:${props.documentId}:${props.name}`,
  });
}
