import { formatLocale, t } from '@app/lib/i18n';
import { Button, cn } from '@ui';
import { match } from 'ts-pattern';
import {
  type ChatUsageLevel,
  formatUsageReset,
  type MeteredChatUsage,
} from '../core/chat-usage';

/**
 * A small ring in a composer's controls that fills as the month's AI is used,
 * turning to the warning and then the failure color as it runs out. Its
 * tooltip says how much and when it resets; pressing it calls `onOpen`.
 */
export function ChatUsageMeter(props: {
  usage: MeteredChatUsage;
  onOpen: () => void;
  ref?: (element: HTMLButtonElement) => void;
}) {
  const tooltip = () => {
    const reset = usageResetText(props.usage);
    const label = usageLabel(props.usage);
    return reset ? `${label} · ${reset}` : label;
  };
  return (
    <Button
      ref={props.ref}
      aria-label={tooltip()}
      tooltip={tooltip()}
      variant="ghost"
      size="icon-md"
      class={cn('shrink-0', usageLevelClass(props.usage.level))}
      data-usage-level={props.usage.level}
      onClick={() => props.onOpen()}
    >
      <UsageRing usage={props.usage} class="size-4.5 touch:size-5" />
    </Button>
  );
}

/** The usage ring: its share filled, in the color of the parent's text. */
export function UsageRing(props: { usage: MeteredChatUsage; class?: string }) {
  // Out fills the ring even below 100% of the allowance (a blocked payment);
  // past 100% on credits the ring is full but keeps its ordinary color.
  const filled = () =>
    props.usage.level === 'out' ? 100 : Math.round(props.usage.percent);
  return (
    <svg
      viewBox="0 0 20 20"
      class={cn('shrink-0 -rotate-90 pointer-events-none', props.class)}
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
  );
}

/** The ring's color class for a usage level. */
export function usageLevelClass(level: ChatUsageLevel) {
  return match(level)
    .with('ok', () => 'text-composer-ink')
    .with('low', () => 'text-warning')
    .with('out', () => 'text-failure')
    .exhaustive();
}

/** How much of the month is used, or that it has run out. */
export function usageLabel(usage: MeteredChatUsage) {
  return usage.level === 'out'
    ? t('aiUsage.meterOut')
    : t('aiUsage.meterLabel', { percent: Math.round(usage.percent) });
}

/** `Resets Jan 1`, or nothing when the reset date is unreadable. */
export function usageResetText(usage: MeteredChatUsage) {
  const reset = formatUsageReset(usage.periodEnd, formatLocale());
  return reset ? t('aiUsage.meterResets', { date: reset }) : undefined;
}
