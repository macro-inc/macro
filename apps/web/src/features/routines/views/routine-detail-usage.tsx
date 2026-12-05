import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import ChartBarIcon from '@icon/system/regular/chart-bar.svg';
import type {
  RoutineUsageSummary,
  RunUsage,
} from '@service-scheduled-action/generated/schemas';
import { Button } from '@ui';
import { type Accessor, type JSX, Show } from 'solid-js';
import { UsageSummaryRow } from '../components/usage-summary';
import { atLeast, usageLong, usageShort } from '../components/usage-text';
import type { RoutineUsage, UsageRead } from '../context/usage';
import type { HistoryRecord } from '../core/history';
import type { StepDraft } from '../core/routine-steps';
import {
  billedTotal,
  hasUsage,
  lowerBound,
  runBilledTotal,
  type UsageUnit,
  type UsageWindow,
  windowRuns,
} from '../core/usage';
import type { HistoryUsage } from './routine-history';
import { RunUsageChip } from './run-usage';
import {
  type CreatedRoutineInfo,
  UsageSummary,
  windowLabel,
} from './usage-summary';

type DetailUsageInputs = {
  routineId: Accessor<string>;
  routineName: Accessor<string>;
  /** The routine's steps now. */
  steps: Accessor<StepDraft[] | undefined>;
  /** The steps of the configuration a run used, when the routine still has it. */
  stepsOf: (record: HistoryRecord) => StepDraft[] | undefined;
  records: Accessor<readonly HistoryRecord[]>;
  created: Accessor<readonly CreatedRoutineInfo[]>;
  window: Accessor<UsageWindow>;
  onWindow: (window: UsageWindow) => void;
  summaryOpen: Accessor<boolean>;
  onSummaryOpen: (open: boolean) => void;
  onOpenRoutine: (id: string) => void;
  /** Open a run's usage in a bottom sheet, as touch screens do. */
  sheet: boolean;
};

/** A routine's usage on its page: the Overview's chip and the runs list's. */
export type DetailUsage = {
  history: HistoryUsage;
  /** The last 30 days, which opens the summary; nothing until it is read. */
  OverviewChip: (props: { onOpen: () => void }) => JSX.Element;
};

/** What a summary read says once it and the plan are both known. */
function readyWith(
  read: UsageRead<RoutineUsageSummary>,
  unit: UsageUnit | undefined
) {
  return unit && read.status === 'ready'
    ? { unit, summary: read.value }
    : undefined;
}

/** A run's own tool calls at Ask AI step `index`, when it recorded them. */
function toolCallsAt(record: HistoryRecord, index: number) {
  const step = record.steps?.find(
    (each) => each.kind === 'agent' && Number(each.path) === index
  );
  return step?.kind === 'agent' ? step.toolCalls : undefined;
}

/**
 * Builds the routine page's usage parts over `usage`. Call it under the
 * owner that should hold its reads.
 */
export function createDetailUsage(
  usage: RoutineUsage,
  inputs: DetailUsageInputs
): DetailUsage {
  const month = usage.summary(() => '30d');
  const chosen = usage.summary(inputs.window);
  // Phases of the routine view's load: the Overview's 30 days, and the
  // summary while it is open (a new window while the view loads, too).
  usePending(
    'routine.usage.month',
    () => !usage.unit() || month().status === 'pending'
  );
  usePending(
    'routine.usage.summary',
    () => inputs.summaryOpen() && chosen().status === 'pending',
    { 'usage.window': inputs.window() }
  );
  const runText = (read: UsageRead<RunUsage>) => {
    const unit = usage.unit();
    if (!unit || read.status !== 'ready') return undefined;
    // A run's share leaves out its code rewrites, as every total does.
    const total = runBilledTotal(read.value);
    if (!hasUsage(total)) return undefined;
    return atLeast(usageShort(total, unit), read.value.partial);
  };
  const history: HistoryUsage = {
    get summaryOpen() {
      return inputs.summaryOpen();
    },
    onSummaryOpen: inputs.onSummaryOpen,
    row: (state) => {
      const ready = () => readyWith(chosen(), usage.unit());
      const runs = () => {
        const current = ready();
        if (!current) return t('routineUsage.loading');
        const counts = windowRuns(
          inputs.records(),
          current.summary.from,
          current.summary.to
        );
        return t('routineUsage.summaryRuns', {
          count: counts.all,
          acted: counts.acted,
          failed: counts.failed,
        });
      };
      return (
        <UsageSummaryRow
          window={windowLabel(inputs.window())}
          runs={runs()}
          usage={(() => {
            const current = ready();
            return current
              ? atLeast(
                  usageShort(billedTotal(current.summary), current.unit),
                  lowerBound(current.summary)
                )
              : undefined;
          })()}
          selected={state.selected}
          onSelect={state.onSelect}
        />
      );
    },
    summary: (runRow) => (
      <UsageSummary
        unit={usage.unit()}
        read={chosen()}
        window={inputs.window()}
        onWindow={inputs.onWindow}
        routineId={inputs.routineId()}
        steps={inputs.steps()}
        records={inputs.records()}
        created={inputs.created()}
        onOpenRoutine={inputs.onOpenRoutine}
        runRow={runRow}
      />
    ),
    runUsage: (runId) => {
      const read = usage.run(runId);
      return () => runText(read());
    },
    runAside: (record) => {
      const id = record.id;
      if (!id) return null;
      const read = usage.run(() => id);
      return (
        <RunUsageChip
          usage={read()}
          unit={usage.unit()}
          steps={inputs.stepsOf(record)}
          toolCalls={(index) => toolCallsAt(record, index)}
          routineName={inputs.routineName()}
          created={(record.created?.length ?? 0) > 0}
          sheet={inputs.sheet}
        />
      );
    },
  };
  return {
    history,
    OverviewChip: (props) => (
      <Show
        when={(() => {
          const ready = readyWith(month(), usage.unit());
          const total = ready && billedTotal(ready.summary);
          return ready && total && hasUsage(total)
            ? atLeast(usageLong(total, ready.unit), lowerBound(ready.summary))
            : undefined;
        })()}
      >
        {(text) => (
          <Button
            variant="secondary"
            size="xs"
            aria-label={t('routineUsage.overviewChipLabel', { usage: text() })}
            onClick={() => props.onOpen()}
          >
            <ChartBarIcon class="size-3.5" />
            {t('routineUsage.overviewChip', { usage: text() })}
            <CaretRightIcon class="size-3 text-ink-muted" />
          </Button>
        )}
      </Show>
    ),
  };
}
