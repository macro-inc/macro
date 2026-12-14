import { querySnapshot } from '@app/lib/graphql-cache/exchange/live-query';
import { formatLocale, t } from '@app/lib/i18n';
import {
  beginInteraction,
  TraceFlow,
  usePending,
} from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import Checks from '@icon/system/regular/checks.svg';
import Desktop from '@icon/system/regular/desktop.svg';
import DeviceMobile from '@icon/system/regular/device-mobile-speaker.svg';
import Question from '@icon/system/regular/question.svg';
import { useMessageReadReceiptEvents } from '@queries/email/read-receipts';
import { queryReadyGate } from '@queries/gate';
import { Button, Popover, Spinner, Tooltip } from '@ui';
import { createSignal, For, Match, Show, Suspense, Switch } from 'solid-js';
import { formatShortDateTime } from '../core/format-email-date';
import type { ReadReceipt, ReadReceiptActivity } from '../core/read-receipt';

function activityTime(value: string): string {
  const date = new Date(value);
  const ageMinutes = Math.max(
    0,
    Math.floor((Date.now() - date.getTime()) / 60_000)
  );
  const locale = formatLocale();
  const time = new Intl.DateTimeFormat(locale, {
    hour: 'numeric',
    minute: '2-digit',
  }).format(date);
  if (ageMinutes < 24 * 60) {
    const relative = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' });
    const ago =
      ageMinutes < 60
        ? relative.format(-ageMinutes, 'minute')
        : relative.format(-Math.floor(ageMinutes / 60), 'hour');
    return `${time} (${ago})`;
  }
  return formatShortDateTime(date);
}

function ReceiptDevice(props: { device: ReadReceiptActivity['device'] }) {
  const label = () =>
    props.device === 'phone'
      ? t('emailThread.receiptsPhone')
      : props.device === 'computer'
        ? t('emailThread.receiptsComputer')
        : t('emailThread.receiptsUnknownDevice');
  return (
    <Tooltip label={label()}>
      <span aria-label={label()} class="shrink-0">
        <Switch fallback={<Question class="size-4" aria-hidden="true" />}>
          <Match when={props.device === 'computer'}>
            <Desktop class="size-4" aria-hidden="true" />
          </Match>
          <Match when={props.device === 'phone'}>
            <DeviceMobile class="size-4" aria-hidden="true" />
          </Match>
        </Switch>
      </span>
    </Tooltip>
  );
}

export function ReadReceiptActivityMarker(props: {
  activity: ReadReceiptActivity;
}) {
  return <ReceiptDevice device={props.activity.device} />;
}

function History(props: {
  threadId: string;
  messageId: string;
  receipt: ReadReceipt;
}) {
  const query = useMessageReadReceiptEvents(
    () => props.threadId,
    () => props.messageId,
    () => true
  );
  usePending('email.receipt_history', () => query.isLoading);
  const events = () =>
    !query.isError && queryReadyGate(query)
      ? querySnapshot(query.data).pages.flatMap((page) => page.events)
      : [];
  return (
    <>
      <Popover.Section>
        <Popover.Title class="text-sm font-medium">
          {t('emailThread.receiptsImageLoads', {
            count: props.receipt.openCount,
          })}
        </Popover.Title>
        <p class="text-xs text-ink-muted">
          {t('emailThread.receiptsApproximate')}
        </p>
      </Popover.Section>
      <Popover.Section class="max-h-80 overflow-y-auto scroll-fade-y">
        <Show when={query.isLoading}>
          <Spinner decorative />
          <span class="sr-only">{t('emailThread.receiptsLoading')}</span>
        </Show>
        <Show when={query.isError}>
          <p class="text-sm">{t('emailThread.receiptsFailed')}</p>
          <Button
            size="sm"
            variant="ghost"
            onClick={() =>
              fireAndForget(query.refetch(), 'email-receipt-history')
            }
          >
            {t('emailThread.receiptsRetry')}
          </Button>
        </Show>
        <Show when={query.isSuccess && events().length === 0}>
          <p class="text-sm text-ink-muted">{t('emailThread.receiptsEmpty')}</p>
        </Show>
        <For each={events()}>
          {(event) => (
            <div class="flex items-center gap-2 text-xs py-1">
              <ReceiptDevice device={event.device} />
              <span class="min-w-0 flex-1">
                {event.source === 'macro'
                  ? (event.reader_name ?? t('emailThread.receiptsMacroReader'))
                  : event.source === 'proxy'
                    ? t('emailThread.receiptsProxy')
                    : t('emailThread.receiptsUnknownReader')}
              </span>
              <time
                dateTime={event.observed_at}
                class="tabular-nums text-ink-muted"
              >
                {activityTime(event.observed_at)}
              </time>
            </div>
          )}
        </For>
        <Show when={query.hasNextPage}>
          <Button
            size="sm"
            variant="ghost"
            disabled={query.isFetchingNextPage}
            onClick={() =>
              fireAndForget(query.fetchNextPage(), 'email-receipt-history')
            }
          >
            {t('emailThread.receiptsLoadMore')}
          </Button>
        </Show>
      </Popover.Section>
      <Show
        when={
          (props.receipt.historicalOpenCount ?? props.receipt.openCount) > 0
        }
      >
        <Popover.Section>
          <p class="text-xs text-ink-muted">
            {t('emailThread.receiptsHistorical', {
              count:
                props.receipt.historicalOpenCount ?? props.receipt.openCount,
            })}
          </p>
        </Popover.Section>
      </Show>
      <Popover.Section>
        <p class="text-xs text-ink-muted">{t('emailThread.receiptsShared')}</p>
      </Popover.Section>
    </>
  );
}

export function ReadReceiptHistory(props: {
  threadId: string;
  messageId: string;
  receipt: ReadReceipt;
}) {
  const [open, setOpen] = createSignal(false);
  const changeOpen = (value: boolean) => {
    const interaction = beginInteraction('email.receipt_history');
    try {
      setOpen(value);
    } finally {
      interaction.end();
    }
  };
  return (
    <Popover open={open()} onOpenChange={changeOpen}>
      <Popover.Trigger
        as={Button}
        size="sm"
        variant="ghost"
        aria-label={t('emailThread.receiptsTitle')}
        onClick={(event) => event.stopPropagation()}
      >
        <Checks class="size-3.5" aria-hidden="true" />
        <span class="text-xs">
          {props.receipt.openCount > 0
            ? t('emailThread.receiptsImageLoads', {
                count: props.receipt.openCount,
              })
            : t('emailThread.receiptsNoActivity')}
        </span>
      </Popover.Trigger>
      <Popover.Content class="min-w-72 max-w-sm">
        <Show when={open()}>
          <Suspense fallback={<Spinner decorative />}>
            <TraceFlow name="email.receipt_history" key={() => props.messageId}>
              <History {...props} />
            </TraceFlow>
          </Suspense>
        </Show>
      </Popover.Content>
    </Popover>
  );
}
