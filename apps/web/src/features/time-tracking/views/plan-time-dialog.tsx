import { t } from '@app/lib/i18n';
import { createNaturalTime } from '@core/natural-time/create-natural-time';
import { fireAndForget } from '@core/util/fireAndForget';
import type { ManagedDialogProps } from '@ui';
import { createSignal, type JSX } from 'solid-js';
import { planReasonText } from '../components/plan-text';
import { PlanTimeMenu } from '../components/plan-time-menu';
import type { PlanOption } from '../core/plan-phrase';
import { createPlanOptions } from '../primitives/create-plan-options';
import type { TimeWriteResult } from '../queries/write-result';

export type PlanSpan = { start: Date; end: Date };

type PlanTimeDialogProps = ManagedDialogProps & {
  taskName: string;
  plan: (span: PlanSpan) => Promise<TimeWriteResult<unknown>>;
  onPlanned?: (span: PlanSpan) => void;
};

/** The typed line that plans time on one task, from B. */
export function PlanTimeDialog(props: PlanTimeDialogProps): JSX.Element {
  const [query, setQuery] = createSignal('');
  const [pending, setPending] = createSignal(false);
  const [error, setError] = createSignal<string>();
  const choices = createPlanOptions(query, createNaturalTime());
  const reason = () => {
    const current = choices().reason;
    return current ? planReasonText(current) : undefined;
  };

  const plan = async (option: PlanOption) => {
    setPending(true);
    setError(undefined);
    const span = { start: option.start, end: option.end };
    const result = await props.plan(span);
    setPending(false);
    if (result.isErr()) {
      const refusal = result.error;
      setError(
        refusal.kind === 'refused' && refusal.code === 'FORBIDDEN'
          ? t('timeTracking.planNotAllowed')
          : t('timeTracking.planFailed')
      );
      return;
    }
    props.onOpenChange(false);
    props.onPlanned?.(span);
  };

  return (
    <PlanTimeMenu
      open={props.open}
      onOpenChange={(open) => {
        if (!pending()) props.onOpenChange(open);
      }}
      taskName={props.taskName}
      query={query()}
      onQueryChange={(value) => {
        setQuery(value);
        setError(undefined);
      }}
      options={choices().options}
      reason={reason()}
      pending={pending()}
      error={error()}
      onPlan={(option) => fireAndForget(plan(option), 'time-tracking-plan')}
    />
  );
}
