import { getAllowedHttpUrl } from '@core/util/url';
import {
  CheckStateIcon,
  checkDurationText,
} from '@entity/composed/list-entity/foreign';
import ArrowUpRight from '@icon/system/regular/arrow-up-right.svg';
import type { GithubPullRequestCheckRun } from '@service-storage/generated/schemas';
import { mergeRefs } from '@solid-primitives/refs';
import { cn, Tooltip } from '@ui';
import {
  createEffect,
  createSignal,
  type JSX,
  on,
  onCleanup,
  Show,
  splitProps,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { checkOutcome } from '../../data/checks';

type PrCheckTargetProps = JSX.HTMLAttributes<HTMLElement> &
  Pick<JSX.AnchorHTMLAttributes<HTMLAnchorElement>, 'href' | 'target' | 'rel'>;

/** Tooltip's polymorphic target remains a noninteractive row when no URL exists. */
function PrCheckTarget(props: PrCheckTargetProps) {
  const [local, rest] = splitProps(props, ['href', 'children', 'ref']);
  return (
    <Dynamic
      component={local.href ? 'a' : 'div'}
      ref={mergeRefs(local.ref)}
      href={local.href}
      {...rest}
    >
      {local.children}
    </Dynamic>
  );
}

/** The check owns one external link; optional mutation buttons remain siblings. */
export function PrCheckRunRow(props: {
  check: GithubPullRequestCheckRun;
  displayName?: string;
  density: 'compact' | 'merge' | 'dialog' | 'touch';
  actions?: JSX.Element;
  class?: string;
}) {
  const state = () => {
    const outcome = checkOutcome(props.check);
    if (outcome === 'failed') return 'failure';
    if (outcome === 'pending') return 'running';
    if (outcome === 'passed') return 'success';
    return 'skipped';
  };
  const [now, setNow] = createSignal(Date.now());
  createEffect(
    on(
      () =>
        props.check.status === 'in_progress' &&
        checkOutcome(props.check) === 'pending' &&
        !props.check.completedAt &&
        !!props.check.startedAt,
      (running) => {
        if (!running) return;
        setNow(Date.now());
        const timer = setInterval(() => setNow(Date.now()), 1000);
        onCleanup(() => clearInterval(timer));
      }
    )
  );
  const duration = () => checkDurationText(props.check, now());
  const url = () => getAllowedHttpUrl(props.check.url);
  let name: HTMLSpanElement | undefined;
  return (
    <div
      class={cn(
        'flex min-w-0 shrink-0 items-center',
        props.density === 'compact' && 'h-7.5 touch:h-11',
        props.density === 'merge' && 'h-8 touch:h-11',
        props.density === 'dialog' && 'h-9 touch:h-11',
        props.density === 'touch' && 'h-11',
        props.class
      )}
    >
      <Tooltip.Root measureTarget={() => name}>
        <Tooltip.Trigger
          as={PrCheckTarget}
          href={url()}
          target={url() ? '_blank' : undefined}
          rel={url() ? 'noreferrer' : undefined}
          tabIndex={url() ? undefined : -1}
          data-press-surface={url() ? '' : undefined}
          class={cn(
            'group/check-link flex h-full min-w-0 flex-1 items-center gap-2 rounded-md px-2 text-left',
            props.density === 'dialog' && 'gap-2.5',
            props.density === 'touch' && 'gap-3 rounded-[1.25rem] px-3',
            url() &&
              'not-touch:hover:overlay-hover not-touch:active:overlay-active focus-visible:outline-2 focus-visible:outline-edge-focus'
          )}
        >
          <CheckStateIcon
            state={state()}
            circle
            size={props.density === 'touch' ? 'lg' : 'md'}
          />
          <span class="flex min-w-0 flex-1 items-center gap-1">
            <span
              ref={(element) => {
                name = element;
              }}
              class="min-w-0 truncate text-sm text-ink-muted"
            >
              {props.displayName ?? props.check.name}
            </span>
            <span
              class="inline-flex size-3.5 shrink-0 items-center justify-center"
              aria-hidden="true"
            >
              <Show when={url()}>
                <ArrowUpRight class="size-3.5 text-ink-muted opacity-0 not-touch:group-hover/check-link:opacity-100 group-focus-visible/check-link:opacity-100" />
              </Show>
            </span>
          </span>
          <Show when={duration()}>
            {(value) => (
              <span class="shrink-0 text-xs text-ink-extra-muted tabular-nums">
                {value()}
              </span>
            )}
          </Show>
        </Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content>{props.check.name}</Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
      {props.actions}
    </div>
  );
}
