import { t } from '@app/lib/i18n';
import { LoadErrorPanel } from '@core/component/EntityLoadGate';
import { EmptyStatePanel } from '@ui';
import { Match, Switch } from 'solid-js';
import { useAgentSession } from '../context/AgentSessionContext';

/**
 * What an agent session shows in place of a transcript it could not open:
 * a create that failed, a viewer who was refused, a session that no longer
 * exists, or a load that failed and may be retried. Only the first and last
 * offer a retry; the others would get the same answer again.
 */
export function SessionLoadFailure() {
  const {
    accessDenied,
    notFound,
    loadRetryable,
    retryLoad,
    startupError,
    retryStartup,
  } = useAgentSession();
  return (
    <Switch
      fallback={
        <LoadErrorPanel
          title={t('agentSessionLoad.loadFailedTitle')}
          onRetry={loadRetryable() ? retryLoad : undefined}
        />
      }
    >
      <Match when={startupError()}>
        {(error) => (
          <EmptyStatePanel
            centered
            title={t('agentSessionLoad.startFailedTitle')}
            description={error()}
            primaryAction={
              retryStartup()
                ? {
                    label: t('agentSessionLoad.retry'),
                    onClick: () => retryStartup()?.(),
                  }
                : undefined
            }
          />
        )}
      </Match>
      <Match when={accessDenied()}>
        <EmptyStatePanel
          centered
          title={t('agentSessionLoad.noAccessTitle')}
          description={t('agentSessionLoad.noAccessDescription')}
        />
      </Match>
      <Match when={notFound()}>
        <EmptyStatePanel
          centered
          title={t('agentSessionLoad.notFoundTitle')}
          description={t('agentSessionLoad.notFoundDescription')}
        />
      </Match>
    </Switch>
  );
}
