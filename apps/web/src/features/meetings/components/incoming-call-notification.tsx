import { t } from '@app/lib/i18n';
import PhoneIcon from '@icon/system/regular/phone.svg';
import PhoneDisconnectIcon from '@icon/system/regular/phone-disconnect.svg';
import { Button, cn, Tooltip } from '@ui';
import { type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';

/**
 * One ringing call in the app-wide incoming call stack: who is calling and
 * where, with the time left to answer as a bar along the card's top edge. It
 * never takes focus from the recipient's work.
 */
export function IncomingCallNotification(props: {
  /** The caller's picture, about 48px. */
  avatar: JSX.Element;
  callerName: string;
  /** Where the call is: "Calling you", "Calling you in #design". */
  detail: string;
  remainingMs: number;
  ringDurationMs: number;
  /**
   * Tucked under the newest call in a collapsed stack: the card shows as a
   * blank sheet peeking out, and its controls are out of reach.
   */
  concealed?: boolean;
  /**
   * Opens the call's conversation without answering, so the call keeps
   * ringing there; `label` names the action. Absent when there is nothing to
   * open (a meeting invitation).
   */
  open?: { label: string; onOpen: () => void };
  onJoin: () => void;
  onDecline: () => void;
}) {
  const remainingSeconds = () => Math.ceil(props.remainingMs / 1000);
  const callerInfo = () => (
    <>
      <span class="flex size-12 shrink-0 items-center justify-center rounded-full">
        {props.avatar}
      </span>
      <span class="block min-w-0 flex-1">
        <TruncatedLine
          text={props.callerName}
          as="span"
          class="block text-base font-semibold text-ink"
          withTooltip={!props.open}
        />
        <TruncatedLine
          text={props.detail}
          as="span"
          class="block text-sm text-ink-muted"
          withTooltip={!props.open}
        />
      </span>
    </>
  );

  return (
    <section
      aria-label={t('calls.incomingCallFrom', { name: props.callerName })}
      aria-hidden={props.concealed || undefined}
      inert={props.concealed}
      class="@container pointer-events-auto relative overflow-hidden rounded-2xl menu-surface motion-safe:animate-incoming-call-in"
    >
      <div
        role="progressbar"
        aria-label={t('calls.ringTimeRemaining')}
        aria-valuemin={0}
        aria-valuemax={props.ringDurationMs / 1000}
        aria-valuenow={remainingSeconds()}
        aria-valuetext={t('calls.ringSecondsRemaining', {
          count: remainingSeconds(),
        })}
        class="absolute inset-x-0 top-0 h-[3px] bg-accent-bg"
      >
        <div
          class="h-full origin-left bg-accent transition-transform duration-100 ease-linear motion-reduce:transition-none"
          style={{
            transform: `scaleX(${props.remainingMs / props.ringDurationMs})`,
          }}
        />
      </div>
      <div
        class={cn(
          'flex flex-col gap-3 p-4 transition-opacity duration-200 motion-reduce:transition-none @sm:flex-row @sm:items-center',
          props.concealed && 'opacity-0'
        )}
      >
        <Show
          when={props.open}
          fallback={
            <div class="flex min-w-0 flex-1 items-center gap-3">
              {callerInfo()}
            </div>
          }
        >
          {(open) => (
            <Tooltip.Root>
              <Tooltip.Trigger
                as="button"
                type="button"
                aria-label={open().label}
                class="-m-1.5 flex min-w-0 flex-1 items-center gap-3 rounded-xl p-1.5 text-left outline-hidden not-touch:hover:bg-hover focus-visible:ring-2 focus-visible:ring-edge-focus"
                onClick={() => open().onOpen()}
              >
                {callerInfo()}
              </Tooltip.Trigger>
              <Tooltip.Portal>
                {/* Above the toast-region surface this card sits on. */}
                <Tooltip.Content class="z-toast-tooltip!">
                  <div class="text-xs">{open().label}</div>
                </Tooltip.Content>
              </Tooltip.Portal>
            </Tooltip.Root>
          )}
        </Show>
        <div class="grid shrink-0 grid-cols-2 gap-2">
          <Button
            variant="danger"
            size="md"
            aria-label={t('calls.declineCallFrom', { name: props.callerName })}
            onClick={props.onDecline}
          >
            <PhoneDisconnectIcon aria-hidden="true" class="size-4" />
            {t('calls.decline')}
          </Button>
          <Button
            variant="success"
            size="md"
            aria-label={t('calls.joinCallFrom', { name: props.callerName })}
            onClick={props.onJoin}
          >
            <PhoneIcon aria-hidden="true" class="size-4" />
            {t('calls.join')}
          </Button>
        </div>
      </div>
    </section>
  );
}

/**
 * One line of the caller's details, cut off with an ellipsis when too long.
 * The full text shows in a tooltip only while it is cut off, and not when the
 * line sits inside the open button, whose own tooltip is the card's one hint.
 */
function TruncatedLine(props: {
  text: string;
  as: 'span';
  class: string;
  withTooltip: boolean;
}) {
  let line: HTMLElement | undefined;
  const content = () => (
    <Dynamic
      component={props.as}
      ref={(element: HTMLElement) => {
        line = element;
      }}
      class={cn('truncate', props.class)}
    >
      {props.text}
    </Dynamic>
  );
  return (
    <Show when={props.withTooltip} fallback={content()}>
      <Tooltip.Root measureTarget={() => line}>
        <Tooltip.Trigger as="div" class="block">
          {content()}
        </Tooltip.Trigger>
        <Tooltip.Portal>
          {/* Above the toast-region surface this card sits on. */}
          <Tooltip.Content class="z-toast-tooltip!">
            <div class="text-xs">{props.text}</div>
          </Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
    </Show>
  );
}
