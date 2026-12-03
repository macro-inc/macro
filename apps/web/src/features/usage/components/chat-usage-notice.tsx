import { formatLocale, t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Show } from 'solid-js';
import { match } from 'ts-pattern';
import { type ChatUsage, formatUsageReset } from '../core/chat-usage';

function noticeText(usage: ChatUsage): string {
  const date = formatUsageReset(usage.periodEnd, formatLocale());
  if (usage.level === 'low')
    return date ? t('aiUsage.low', { date }) : t('aiUsage.lowUndated');
  return match(usage.outReason ?? 'resets')
    .with('add-credits', () => t('aiUsage.outAddCredits'))
    .with('payment-failed', () => t('aiUsage.outPaymentFailed'))
    .with('resets', () =>
      date ? t('aiUsage.outResets', { date }) : t('aiUsage.outUndated')
    )
    .exhaustive();
}

/**
 * A line above an AI composer once AI usage runs low or out, so the user
 * hears before a reply stops midway, with a way to Settings › Usage to add
 * credits or change plan. Nothing while there is plenty left. `floating` sets
 * it on the chrome island, for a composer that floats over content.
 */
export function ChatUsageNotice(props: {
  usage: ChatUsage;
  onOpen: () => void;
  floating?: boolean;
}) {
  const line = () => (
    <div
      role="status"
      data-testid="chat-usage-notice"
      class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5 text-xs"
      classList={{
        'px-1 pb-2': !props.floating,
        'text-warning-ink': props.usage.level === 'low',
        'text-failure-ink': props.usage.level === 'out',
      }}
    >
      <span class="min-w-0">{noticeText(props.usage)}</span>
      <Button variant="link" size="xs" onClick={() => props.onOpen()}>
        {t('aiUsage.viewUsage')}
      </Button>
    </div>
  );
  return (
    <Show when={props.usage.level !== 'ok'}>
      <Show when={props.floating} fallback={line()}>
        <div class="island mb-2 flex w-fit max-w-full items-center rounded-full py-1 pr-1 pl-3">
          {line()}
        </div>
      </Show>
    </Show>
  );
}
