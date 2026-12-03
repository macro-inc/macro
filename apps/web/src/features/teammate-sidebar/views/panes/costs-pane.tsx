import { formatLocale, t } from '@app/lib/i18n';
import { thrownResultErrorHasCode } from '@core/util/result';
import { useTeamAgentCostsQuery } from '@queries/team-agents/oversight';
import type { TeamAgent } from '@service-auth/team-agents';
import { For, Match, Show, Switch } from 'solid-js';
import { currentCostMonth, daysSoFar, formatCents } from '../../core/costs';
import {
  PaneError,
  PaneHeading,
  PaneLoading,
  PaneMessage,
} from './pane-states';

/**
 * What the teammate's AI models cost this month at API prices, in total and
 * per day so far, and how much of it counts against the AI allowance.
 */
export function CostsPane(props: { agent: TeamAgent }) {
  const month = currentCostMonth(new Date());
  const costs = useTeamAgentCostsQuery(
    () => props.agent.userId,
    () => month
  );
  const money = (cents: number) => formatCents(cents, formatLocale());

  return (
    <div data-teammate-costs class="flex min-h-0 flex-1 flex-col">
      <PaneHeading
        title={t('teammateSidebar.costs')}
        detail={t('teammateSidebar.monthToDate')}
      />
      <Switch>
        <Match when={costs.isPending}>
          <PaneLoading rows={4} />
        </Match>
        <Match
          when={
            costs.isError && thrownResultErrorHasCode(costs.error, 'FORBIDDEN')
          }
        >
          <PaneMessage title={t('teammateSidebar.adminsOnly')} />
        </Match>
        <Match when={costs.isError}>
          <PaneError
            title={t('teammateSidebar.costsFailed')}
            onRetry={() => costs.refetch()}
          />
        </Match>
        <Match when={costs.isSuccess && costs.data}>
          {(current) => {
            const days = () => daysSoFar(current().days, new Date());
            const peak = () =>
              Math.max(1, ...days().map((day) => day.modelCostCents));
            return (
              <div class="flex flex-col gap-4 px-4 pb-4">
                <div class="flex flex-col gap-1">
                  <p
                    data-teammate-costs-total
                    class="text-3xl font-semibold tabular-nums text-ink"
                  >
                    {money(current().totalCostCents)}
                  </p>
                  <p
                    data-teammate-costs-counted
                    class="text-xs tabular-nums text-ink-muted"
                  >
                    {t('teammateSidebar.costsCounted', {
                      amount: money(current().countedCostCents),
                    })}
                  </p>
                </div>
                <Show
                  when={current().totalCostCents > 0}
                  fallback={
                    <PaneMessage title={t('teammateSidebar.costsEmpty')} />
                  }
                >
                  <section class="flex flex-col gap-2">
                    <h4 class="text-xs font-medium text-ink-muted">
                      {t('teammateSidebar.costsPerDay')}
                    </h4>
                    <ol
                      aria-label={t('teammateSidebar.costsPerDay')}
                      class="flex flex-col gap-1"
                    >
                      <For each={[...days()].reverse()}>
                        {(day) => (
                          <li class="grid grid-cols-[3.5rem_1fr_4rem] items-center gap-2 text-xs">
                            <span class="text-ink-muted tabular-nums">
                              {new Intl.DateTimeFormat(formatLocale(), {
                                month: 'short',
                                day: 'numeric',
                                timeZone: 'UTC',
                              }).format(new Date(`${day.date}T00:00:00Z`))}
                            </span>
                            <span class="h-2 overflow-hidden rounded-full bg-skeleton">
                              <span
                                class="block h-full rounded-full bg-accent"
                                style={{
                                  width: `${(day.modelCostCents / peak()) * 100}%`,
                                }}
                              />
                            </span>
                            <span class="text-right tabular-nums text-ink">
                              {money(day.modelCostCents)}
                            </span>
                          </li>
                        )}
                      </For>
                    </ol>
                  </section>
                </Show>
                <p class="text-xs text-ink-muted">
                  {t('teammateSidebar.costsNote')}
                </p>
              </div>
            );
          }}
        </Match>
      </Switch>
    </div>
  );
}
