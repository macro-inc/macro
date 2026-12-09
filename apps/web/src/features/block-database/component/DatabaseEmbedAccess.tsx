import { usePending } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Skeleton } from '@ui';
import { createEffect, Match, on, Show, Switch } from 'solid-js';
import {
  AccessRequestError,
  useShareRequests,
} from '../../access-requests/access-requests';
import type { ShareEntity } from '../../access-requests/core/types';
import { createRequestComposer } from '../../access-requests/primitives/request-composer';

export function DatabaseEmbedUnavailable(props: { onRetry: () => void }) {
  return (
    <div class="flex flex-wrap items-center justify-between gap-2 px-3 py-3 text-sm text-ink-muted">
      <p role="status">This database is unavailable.</p>
      <Button variant="ghost" size="sm" onClick={props.onRetry}>
        Retry
      </Button>
    </div>
  );
}

/** Initial View access to a database, from its card in a shared editor. */
export function DatabaseEmbedAccess(props: {
  entity: ShareEntity;
  onGranted: () => void;
  onRetry: () => void;
}) {
  const source = useShareRequests(
    () => props.entity,
    () => true,
    { readDirectGrants: false }
  );
  const composer = createRequestComposer(source, () => ['view']);
  usePending('database.embed.access-request', source.loading);
  createEffect(
    on(
      () =>
        !source.loading() && !source.notFound() && !source.error()
          ? source.state()?.accessLevel
          : undefined,
      (level) => {
        if (level) props.onGranted();
      }
    )
  );

  const denied = () => {
    if (source.notFound()) return false;
    const state = source.state();
    return !!state && state.accessLevel == null;
  };
  const canSend = () =>
    !source.busy() &&
    !source.loading() &&
    !source.error() &&
    !source.notFound() &&
    !composer.pending() &&
    !composer.coolingDown() &&
    composer.levels().includes('view');
  const send = async () => {
    if (!canSend()) return;
    try {
      await composer.send();
    } catch {
      // The sharing source exposes the write failure and a retry action.
    }
  };

  return (
    <Switch fallback={<DatabaseEmbedUnavailable onRetry={props.onRetry} />}>
      <Match when={source.loading()}>
        <Skeleton.Root label="Loading access request" class="px-3 py-3">
          <Skeleton.Line size="sm" class="w-36" />
        </Skeleton.Root>
      </Match>
      <Match when={!source.notFound() && source.error()}>
        <div class="px-3 py-2">
          <Show when={denied() && composer.pending()}>
            <span role="status" class="text-sm font-medium text-ink-muted">
              Access requested
            </span>
          </Show>
          <AccessRequestError source={source} />
        </div>
      </Match>
      <Match when={denied()}>
        <div class="flex flex-wrap items-center justify-between gap-2 px-3 py-3 text-sm">
          <p class="text-ink-muted">You don’t have access to this database.</p>
          <Switch>
            <Match when={composer.pending()}>
              <span role="status" class="font-medium text-ink-muted">
                Access requested
              </span>
            </Match>
            <Match when={composer.levels().includes('view')}>
              <Show
                when={composer.coolingDown()}
                fallback={
                  <Button
                    variant="primary"
                    size="sm"
                    disabled={!canSend()}
                    onClick={() => fireAndForget(send(), 'access-requests')}
                  >
                    {source.busy() ? 'Requesting access…' : 'Request access'}
                  </Button>
                }
              >
                <span role="status" class="text-xs text-ink-muted">
                  You can request access again after{' '}
                  {new Date(composer.retryAfter()!).toLocaleString()}.
                </span>
              </Show>
            </Match>
          </Switch>
        </div>
      </Match>
    </Switch>
  );
}
