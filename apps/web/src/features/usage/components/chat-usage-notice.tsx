import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Show } from 'solid-js';
import type { ChatUsage } from '../core/chat-usage';
import { formatUsageReset } from './chat-usage-meter';

/**
 * A line above an AI composer once AI usage runs low or out, so the user
 * hears before a reply stops midway, with a way to Settings › Usage to add
 * credits or change plan. Nothing while there is plenty left.
 */
export function ChatUsageNotice(props: {
  usage: ChatUsage;
  onOpen: () => void;
}) {
  const reset = () => formatUsageReset(props.usage.periodEnd) ?? '';
  return (
    <Show when={props.usage.level !== 'ok'}>
      <div
        role="status"
        data-testid="chat-usage-notice"
        class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5 px-1 pb-2 text-xs"
        classList={{
          'text-warning-ink': props.usage.level === 'low',
          'text-failure-ink': props.usage.level === 'out',
        }}
      >
        <span class="min-w-0">
          {props.usage.level === 'out'
            ? t('aiUsage.out', { date: reset() })
            : t('aiUsage.low', { date: reset() })}
        </span>
        <Button variant="link" size="xs" onClick={() => props.onOpen()}>
          {t('aiUsage.viewUsage')}
        </Button>
      </div>
    </Show>
  );
}
