import { formatLocale, t } from '@app/lib/i18n';
import { Button, cn } from '@ui';
import { match } from 'ts-pattern';
import type { ChatUsage } from '../core/chat-usage';

/** The allowance's reset day, `Jan 1`, in the interface language. */
export function formatUsageReset(periodEnd: string): string | undefined {
  const date = new Date(periodEnd);
  if (Number.isNaN(date.getTime())) return;
  return new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
  }).format(date);
}

/**
 * A small ring in a composer's controls that fills as the month's AI is used,
 * turning to the warning and then the failure color as it runs out. Its
 * tooltip says how much and when it resets; pressing it opens Settings › Usage.
 */
export function ChatUsageMeter(props: {
  usage: ChatUsage;
  onOpen: () => void;
}) {
  const percent = () => Math.round(props.usage.percent);
  const label = () =>
    props.usage.level === 'out'
      ? t('aiUsage.meterOut')
      : t('aiUsage.meterLabel', { percent: percent() });
  const tooltip = () => {
    const reset = formatUsageReset(props.usage.periodEnd);
    return reset
      ? `${label()} · ${t('aiUsage.meterResets', { date: reset })}`
      : label();
  };
  // Out fills the ring even below 100% of the allowance (a blocked payment);
  // past 100% on credits the ring is full but keeps its ordinary color.
  const filled = () => (props.usage.level === 'out' ? 100 : percent());
  return (
    <Button
      aria-label={tooltip()}
      tooltip={tooltip()}
      variant="ghost"
      size="icon-md"
      class={cn(
        'shrink-0',
        match(props.usage.level)
          .with('ok', () => 'text-composer-ink')
          .with('low', () => 'text-warning')
          .with('out', () => 'text-failure')
          .exhaustive()
      )}
      data-usage-level={props.usage.level}
      onClick={() => props.onOpen()}
    >
      <svg
        viewBox="0 0 20 20"
        class="size-4.5 touch:size-5 shrink-0 -rotate-90 pointer-events-none"
        aria-hidden="true"
      >
        <circle
          cx="10"
          cy="10"
          r="7.5"
          fill="none"
          stroke="currentColor"
          stroke-width="2.5"
          class="opacity-25"
        />
        <circle
          cx="10"
          cy="10"
          r="7.5"
          fill="none"
          stroke="currentColor"
          stroke-width="2.5"
          stroke-linecap="round"
          pathLength="100"
          stroke-dasharray={`${filled()} 100`}
          class="transition-[stroke-dasharray] duration-300 motion-reduce:transition-none"
        />
      </svg>
    </Button>
  );
}
