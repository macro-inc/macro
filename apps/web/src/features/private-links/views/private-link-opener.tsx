import { t } from '@app/lib/i18n';
import NoAccessGraphic from '@design/empty-state-no-access.svg';
import { EmptyStatePanel, Spinner } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import type { PrivateLinkOpenerSources } from '../context/contracts';
import { createPrivateLinkOpener } from '../primitives/create-private-link-opener';

function Opening() {
  return (
    <div class="flex size-full flex-col items-center justify-center gap-3 p-6 touch:pt-(--mobile-content-inset-top)">
      <Spinner size="lg" decorative class="text-ink-extra-muted" />
      <p role="status" class="text-sm text-ink-muted">
        {t('privateLinks.opening')}
      </p>
    </div>
  );
}

/**
 * The page a private link opens on, until it opens what it leads to. Every
 * state is the same centered panel on desktop and touch, and none names the
 * item: not its title, type or id.
 */
export function PrivateLinkOpener(props: {
  sources: PrivateLinkOpenerSources;
}) {
  const view = createPrivateLinkOpener(props.sources);

  return (
    <Switch fallback={<Opening />}>
      <Match when={view().t === 'signed-out'}>
        <EmptyStatePanel
          centered
          title={t('privateLinks.signInTitle')}
          description={t('privateLinks.signInBody')}
          primaryAction={{
            label: t('privateLinks.signIn'),
            onClick: () => props.sources.signIn(),
          }}
        />
      </Match>
      <Match when={view().t === 'no-access'}>
        <EmptyStatePanel
          centered
          graphic={NoAccessGraphic}
          graphicClass="mb-6"
          title={t('privateLinks.noAccessTitle')}
          description={
            <>
              {t('privateLinks.noAccessBody')}
              <Show when={props.sources.email()}>
                {(email) => (
                  <span class="mt-1 block">
                    {t('privateLinks.signedInAs', { email: email() })}
                  </span>
                )}
              </Show>
            </>
          }
        />
      </Match>
      <Match when={view().t === 'failed'}>
        <EmptyStatePanel
          centered
          title={t('privateLinks.errorTitle')}
          description={t('privateLinks.errorBody')}
          primaryAction={{
            label: t('privateLinks.retry'),
            onClick: () => props.sources.retry(),
          }}
        />
      </Match>
    </Switch>
  );
}
