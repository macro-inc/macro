import { compactAge } from '@app/features/agents-view/core/format-age';
import { formatLocale, t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { useAccountManagerActivityQuery } from '@queries/account-managers/account-managers';
import { Button } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';

/**
 * What one grant's credential did on the viewer's account, newest first: the
 * method, the matched route template (never the URL), the response status and
 * how long ago, a page at a time.
 */
export function AccountManagerActivity(props: { grantId: string }) {
  const activity = useAccountManagerActivityQuery(() => props.grantId);
  const requests = () =>
    activity.data?.pages.flatMap((page) => page.requests) ?? [];

  return (
    <div class="flex flex-col gap-1 pt-2">
      <Switch>
        <Match when={activity.isPending}>
          <div class="text-xs text-ink-extra-muted">…</div>
        </Match>
        <Match when={activity.isError && requests().length === 0}>
          <div class="text-xs text-ink-muted">
            {t('accountManager.activityLoadFailed')}
          </div>
        </Match>
        <Match when={requests().length === 0}>
          <div class="text-xs text-ink-muted">
            {t('accountManager.activityEmpty')}
          </div>
        </Match>
        <Match when={true}>
          <ul class="flex flex-col">
            <For each={requests()}>
              {(request) => (
                <li class="flex min-w-0 items-baseline gap-2 py-0.5 text-xs">
                  <span class="w-12 shrink-0 font-mono text-ink-muted">
                    {request.method}
                  </span>
                  <span class="min-w-0 flex-1 truncate font-mono text-ink">
                    {request.route ?? t('accountManager.activityUnmatched')}
                  </span>
                  <Show when={request.statusCode}>
                    {(status) => (
                      <span
                        class="shrink-0 font-mono"
                        classList={{
                          'text-failure-ink': status() >= 400,
                          'text-ink-muted': status() < 400,
                        }}
                      >
                        {status()}
                      </span>
                    )}
                  </Show>
                  <time
                    class="w-14 shrink-0 text-right text-ink-extra-muted"
                    datetime={request.occurredAt}
                  >
                    {compactAge(
                      Date.parse(request.occurredAt),
                      Date.now(),
                      formatLocale()
                    )}
                  </time>
                </li>
              )}
            </For>
          </ul>
          <Show when={activity.hasNextPage}>
            <div>
              <Button
                variant="ghost"
                size="sm"
                loading={activity.isFetchingNextPage}
                disabled={activity.isFetchingNextPage}
                onClick={() =>
                  fireAndForget(
                    activity.fetchNextPage(),
                    'account-manager-activity'
                  )
                }
              >
                {t('accountManager.loadMore')}
              </Button>
            </div>
          </Show>
        </Match>
      </Switch>
    </div>
  );
}
