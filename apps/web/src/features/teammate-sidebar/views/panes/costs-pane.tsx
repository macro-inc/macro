import { formatLocale, t } from '@app/lib/i18n';
import { thrownResultErrorHasCode } from '@core/util/result';
import { useTeamAgentCostsQuery } from '@queries/team-agents/oversight';
import type { TeamAgent, TeamAgentCostDay } from '@service-auth/team-agents';
import { For, Match, Show, Switch } from 'solid-js';
import { currentCostMonth, daysSoFar, formatCents } from '../../core/costs';
import {
  PaneError,
  PaneHeading,
  PaneLoading,
  PaneMessage,
} from './pane-states';

/**
 * What the teammate cost this month: AI models at API prices and its
 * computer's time, in total and per day so far. Computer time reads n/a
 * until it is metered.
 */
export function CostsPane(props: { agent: TeamAgent }) {
  const month = currentCostMonth(new Date());
  const costs = useTeamAgentCostsQuery(
    () => props.agent.userId,
    () => month
  );
  const money = (cents: number | null | undefined) =>
    cents == null
      ? t('teammateSidebar.costsComputerUnavailable')
      : formatCents(cents, formatLocale());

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
              Math.max(1, ...days().map((day) => dayTotal(day)));
            return (
              <div class="flex flex-col gap-4 px-4 pb-4">
                <p
                  data-teammate-costs-total
                  class="text-3xl font-semibold tabular-nums text-ink"
                >
                  {money(current().totalCostCents)}
                </p>
                <dl class="flex flex-col gap-1.5 text-sm">
                  <div class="flex justify-between gap-3">
                    <dt class="text-ink-muted">
                      {t('teammateSidebar.costsModels')}
                    </dt>
                    <dd class="tabular-nums text-ink">
                      {money(current().modelCostCents)}
                    </dd>
                  </div>
                  <div class="flex justify-between gap-3">
                    <dt class="text-ink-muted">
                      {t('teammateSidebar.costsComputer')}
                    </dt>
                    <dd class="tabular-nums text-ink">
                      {money(current().computerCostCents)}
                    </dd>
                  </div>
                </dl>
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
                                  width: `${(dayTotal(day) / peak()) * 100}%`,
                                }}
                              />
                            </span>
                            <span class="text-right tabular-nums text-ink">
                              {money(dayTotal(day))}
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

function dayTotal(day: TeamAgentCostDay): number {
  return day.modelCostCents + (day.computerCostCents ?? 0);
}
