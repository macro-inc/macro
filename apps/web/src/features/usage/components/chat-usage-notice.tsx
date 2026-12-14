import { t } from '@app/lib/i18n';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { Button } from '@ui';
import { createSignal, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import type { ChatUsage } from '../core/chat-usage';

/** What the line shows: the sentence, its short form, then no link. */
type NoticeFit = 'full' | 'short' | 'short-alone';

/**
 * A plain line above an AI composer once AI usage runs low or out, so the
 * user hears before a reply stops midway, with a way to Settings › Usage.
 * Nothing while there is plenty left; always, for an agent account, which has
 * no Macro AI at all. It never wraps: where the sentence and
 * View usage don't fit on one line it says `Low usage` / `Out of usage`, and
 * where even that doesn't fit beside View usage it drops the link (Settings ›
 * Usage stays one press away on the ring). It measures copies of both forms,
 * so the choice follows the width it has and the language it is in. Its
 * parent must give it its width (it stretches), not size to its content.
 */
export function ChatUsageNotice(props: {
  usage: ChatUsage;
  onOpen: () => void;
}) {
  const [root, setRoot] = createSignal<HTMLDivElement>();
  const [fullProbe, setFullProbe] = createSignal<HTMLDivElement>();
  const [shortProbe, setShortProbe] = createSignal<HTMLDivElement>();
  const [width, setWidth] = createSignal(0);
  const [fullWidth, setFullWidth] = createSignal(0);
  const [shortWidth, setShortWidth] = createSignal(0);
  createResizeObserver(root, ({ width }) => setWidth(width));
  createResizeObserver(fullProbe, ({ width }) => setFullWidth(width));
  createResizeObserver(shortProbe, ({ width }) => setShortWidth(width));

  const text = () =>
    match(props.usage)
      .with({ level: 'agent' }, () => t('aiUsage.agent'))
      .with({ level: 'out' }, () => t('aiUsage.out'))
      .with({ level: 'ok' }, { level: 'low' }, (usage) =>
        t('aiUsage.low', { percent: Math.round(usage.percent) })
      )
      .exhaustive();
  const shortText = () =>
    match(props.usage.level)
      .with('agent', () => t('aiUsage.agentShort'))
      .with('out', () => t('aiUsage.outShort'))
      .with('ok', 'low', () => t('aiUsage.lowShort'))
      .exhaustive();
  const fit = (): NoticeFit => {
    // Before the first measurement, show the sentence rather than flicker.
    // A pixel of slack: the observer reports only whole-pixel changes, so a
    // stored width can be up to half a pixel out of date.
    if (width() === 0 || fullWidth() + 1 <= width()) return 'full';
    if (shortWidth() + 1 <= width()) return 'short';
    return 'short-alone';
  };
  const link = (probe?: boolean) => (
    <Button
      variant="link"
      size="xs"
      class="shrink-0"
      tabIndex={probe ? -1 : undefined}
      onClick={() => props.onOpen()}
    >
      {t('aiUsage.viewUsage')}
    </Button>
  );
  const row = (
    content: JSX.Element,
    ref?: (element: HTMLDivElement) => void
  ) => (
    <div
      ref={ref}
      class="flex w-max flex-nowrap items-center gap-2 whitespace-nowrap"
    >
      {content}
    </div>
  );

  return (
    <Show when={props.usage.level !== 'ok'}>
      <div
        ref={setRoot}
        data-testid="chat-usage-notice"
        data-fit={fit()}
        class="relative flex w-full min-w-0 items-center overflow-hidden whitespace-nowrap px-1 pb-2 text-xs"
        classList={{
          'text-warning-ink': props.usage.level === 'low',
          'text-failure-ink': props.usage.level === 'out',
          'text-ink-muted': props.usage.level === 'agent',
        }}
      >
        {/* Screen readers hear the sentence once, not each width change. */}
        <span role="status" class="sr-only">
          {text()}
        </span>
        <span aria-hidden="true" class="min-w-0 truncate">
          {fit() === 'full' ? text() : shortText()}
        </span>
        <Show when={fit() !== 'short-alone'}>
          <span class="ml-2 flex shrink-0">{link()}</span>
        </Show>
        {/* Copies of both forms, measured to pick the one that fits. */}
        <div
          aria-hidden="true"
          inert
          class="pointer-events-none invisible absolute top-0 left-0 flex flex-col"
        >
          {row(
            <>
              <span>{text()}</span>
              {link(true)}
            </>,
            setFullProbe
          )}
          {row(
            <>
              <span>{shortText()}</span>
              {link(true)}
            </>,
            setShortProbe
          )}
        </div>
      </div>
    </Show>
  );
}
