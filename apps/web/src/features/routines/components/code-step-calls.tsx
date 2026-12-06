import { t } from '@app/lib/i18n';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { Button, Card, cn, Tabs } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { HistoryCall, HistoryCodeStep } from '../core/history';
import {
  callErrorLine,
  firstProblemCall,
  isProblemCall,
  stepTally,
  writesFirst,
} from '../core/run-summary';
import {
  callStatusText,
  callsText,
  countedLabel,
  formatDuration,
} from './run-text';

type CallsOrder = 'writes' | 'order';

/** A call's status as a dot: green for a write that went through, red for a problem. */
function CallDot(props: { call: HistoryCall }) {
  return (
    <span
      aria-hidden="true"
      class={cn(
        'size-1.5 shrink-0 rounded-full',
        isProblemCall(props.call) && 'bg-failure',
        !isProblemCall(props.call) &&
          props.call.status === 'completed' &&
          (props.call.write ? 'bg-success' : 'bg-edge'),
        props.call.status === 'skipped' && 'border border-ink-extra-muted'
      )}
    />
  );
}

/** What is known about one call: arguments and results are not recorded. */
function CallInspector(props: { call: HistoryCall }) {
  const field = (label: string, value: string) => (
    <div class="contents">
      <dt class="text-ink-muted">{label}</dt>
      <dd class="min-w-0 select-text break-words text-ink">{value}</dd>
    </div>
  );
  return (
    <dl class="ml-3.5 grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1 rounded-lg bg-control px-3 py-2 text-xs">
      {field(t('routineRuns.operation'), props.call.operation)}
      {field(
        t('routineRuns.kind'),
        props.call.write ? t('routineRuns.write') : t('routineRuns.read')
      )}
      {field(t('routineRuns.status'), callStatusText(props.call.status))}
      {field(
        t('routineRuns.started'),
        t('routineRuns.offset', {
          duration: formatDuration(props.call.startedMs),
        })
      )}
      <Show when={props.call.durationMs !== undefined}>
        {field(
          t('routineRuns.tookLabel'),
          formatDuration(props.call.durationMs ?? 0)
        )}
      </Show>
      <Show when={props.call.error?.status}>
        {(status) =>
          field(
            t('routineRuns.responseLabel'),
            t('routineRuns.httpStatus', { status: status() })
          )
        }
      </Show>
      <Show when={props.call.error && callErrorLine(props.call.error)}>
        {(line) => (
          <div class="contents">
            <dt class="text-ink-muted">{t('routineRuns.errorLabel')}</dt>
            <dd class="min-w-0 select-text break-words font-mono text-failure">
              {line()}
            </dd>
          </div>
        )}
      </Show>
    </dl>
  );
}

/** One call: what it was, its operation, how long it took, and its inspector. */
function CallRow(props: {
  call: HistoryCall;
  /** Shown before the label in the In order view, e.g. "+1.2 s". */
  offset?: string;
  open: boolean;
  onToggle: () => void;
}) {
  const problem = () => isProblemCall(props.call);
  return (
    <li class="grid min-w-0 gap-1">
      <div
        class={cn(
          'flex min-w-0 items-center gap-2 rounded-lg px-1.5 py-1 text-xs',
          props.open && 'bg-list-highlighted'
        )}
      >
        <CallDot call={props.call} />
        <Show when={props.offset}>
          <span class="w-14 shrink-0 tabular-nums text-ink-extra-muted">
            {props.offset}
          </span>
        </Show>
        <span
          class={cn(
            'min-w-0 flex-1 truncate',
            problem()
              ? 'text-failure'
              : props.call.write
                ? 'text-ink'
                : 'text-ink-muted'
          )}
        >
          {props.call.label}
        </span>
        <Show when={props.call.status !== 'completed'}>
          <span
            class={cn(
              'shrink-0',
              problem() ? 'text-failure' : 'text-ink-muted'
            )}
          >
            {callStatusText(props.call.status)}
          </span>
        </Show>
        <code class="hidden shrink-0 font-mono text-ink-extra-muted @min-[560px]/runs:inline">
          {props.call.operation}
        </code>
        <span class="w-14 shrink-0 text-right tabular-nums text-ink-extra-muted">
          {props.call.durationMs === undefined
            ? ''
            : formatDuration(props.call.durationMs)}
        </span>
        <Button
          variant="ghost"
          size="xs"
          aria-expanded={props.open}
          aria-label={`${props.open ? t('routineRuns.hide') : t('routineRuns.inspect')} ${props.call.label}`}
          onClick={() => props.onToggle()}
        >
          {props.open ? t('routineRuns.hide') : t('routineRuns.inspect')}
        </Button>
      </div>
      <Show when={props.open}>
        <CallInspector call={props.call} />
      </Show>
    </li>
  );
}

/**
 * A code step's calls, folded to one line. Opened, it lists the calls that
 * didn't go through, then the writes, then the reads grouped by operation;
 * or every call in the order it started. A step with a call that didn't go
 * through opens with that call's inspector showing.
 */
export function CodeStepCalls(props: { step: HistoryCodeStep }) {
  const calls = () => props.step.calls;
  const tally = () => stepTally(props.step);
  const groups = () => writesFirst(calls());
  const readCount = () =>
    groups().reads.reduce((sum, group) => sum + group.calls.length, 0);
  const indexOf = (call: HistoryCall) => calls().indexOf(call);
  const first = firstProblemCall(props.step.calls);
  const [state, setState] = createStore({
    open: Boolean(first),
    order: 'writes' as CallsOrder,
    showReads: false,
    inspected: first ? [first.index] : ([] as number[]),
  });
  const inspecting = (index: number) => state.inspected.includes(index);
  const toggleInspect = (index: number) =>
    setState('inspected', (current) =>
      current.includes(index)
        ? current.filter((each) => each !== index)
        : [...current, index]
    );
  const row = (call: HistoryCall, offset?: string) => (
    <CallRow
      call={call}
      offset={offset}
      open={inspecting(indexOf(call))}
      onToggle={() => toggleInspect(indexOf(call))}
    />
  );
  const summary = () => {
    const elapsed = tally().elapsedMs;
    return elapsed === undefined
      ? callsText(tally())
      : `${callsText(tally())} · ${formatDuration(elapsed)}`;
  };
  return (
    <Show
      when={state.open}
      fallback={
        <Button
          variant="secondary"
          size="sm"
          class="w-fit max-w-full"
          aria-expanded={false}
          onClick={() => setState('open', true)}
        >
          <span class="truncate">{callsText(tally())}</span>
          <CaretDownIcon class="size-3.5 shrink-0" />
        </Button>
      }
    >
      <Card variant="filled" offset={1} class="grid min-w-0 gap-2 p-2">
        <div class="flex min-w-0 flex-wrap items-center justify-between gap-2">
          <Button
            variant="ghost"
            size="sm"
            class="min-w-0"
            aria-expanded={true}
            onClick={() => setState('open', false)}
          >
            <CaretDownIcon class="size-3.5 shrink-0 rotate-180" />
            <span class="truncate">{summary()}</span>
          </Button>
          <Tabs
            aria-label={t('routineRuns.callsOrder')}
            size="xs"
            value={state.order}
            onChange={(order) => setState('order', order)}
            options={[
              { value: 'writes', label: t('routineRuns.writesFirst') },
              { value: 'order', label: t('routineRuns.inOrder') },
            ]}
          />
        </div>
        <Switch>
          <Match when={state.order === 'writes'}>
            <div class="grid min-w-0 gap-3 px-1.5 pb-1">
              <Show when={groups().problems.length}>
                <section class="grid gap-1">
                  <h4 class="px-1.5 text-xs font-medium text-failure">
                    {t('routineRuns.problemsHeading')} ·{' '}
                    {groups().problems.length}
                  </h4>
                  <ul class="grid gap-0.5">
                    <For each={groups().problems}>{(call) => row(call)}</For>
                  </ul>
                </section>
              </Show>
              <Show when={groups().writes.length}>
                <section class="grid gap-1">
                  <h4 class="px-1.5 text-xs font-medium text-ink-muted">
                    {t('routineRuns.changesHeading')} · {groups().writes.length}
                  </h4>
                  <ul class="grid gap-0.5">
                    <For each={groups().writes}>{(call) => row(call)}</For>
                  </ul>
                </section>
              </Show>
              <Show when={groups().reads.length}>
                <section class="grid gap-1">
                  <Button
                    variant="ghost"
                    size="xs"
                    class="w-fit"
                    aria-expanded={state.showReads}
                    onClick={() => setState('showReads', (shown) => !shown)}
                  >
                    <CaretDownIcon
                      class={cn(
                        'size-3 shrink-0 transition-transform duration-120 motion-reduce:transition-none',
                        state.showReads && 'rotate-180'
                      )}
                    />
                    {state.showReads
                      ? t('routineRuns.hideReads', { count: readCount() })
                      : t('routineRuns.showReads', { count: readCount() })}
                  </Button>
                  <Show
                    when={state.showReads}
                    fallback={
                      <p class="truncate px-1.5 text-xs text-ink-extra-muted">
                        {groups()
                          .reads.map((group) =>
                            countedLabel(group.label, group.calls.length)
                          )
                          .join(' · ')}
                      </p>
                    }
                  >
                    <ul class="grid gap-2">
                      <For each={groups().reads}>
                        {(group) => (
                          <li class="grid gap-0.5">
                            {/* A lone call's row already names it. */}
                            <Show when={group.calls.length > 1}>
                              <span class="px-1.5 text-xs text-ink-muted">
                                {countedLabel(group.label, group.calls.length)}
                              </span>
                            </Show>
                            <ul class="grid gap-0.5">
                              <For each={group.calls}>
                                {(call) => row(call)}
                              </For>
                            </ul>
                          </li>
                        )}
                      </For>
                    </ul>
                  </Show>
                </section>
              </Show>
            </div>
          </Match>
          <Match when={state.order === 'order'}>
            <ol class="grid min-w-0 gap-0.5 px-1.5 pb-1">
              <For each={calls()}>
                {(call) =>
                  row(
                    call,
                    t('routineRuns.offset', {
                      duration: formatDuration(call.startedMs),
                    })
                  )
                }
              </For>
            </ol>
          </Match>
        </Switch>
        <Show when={props.step.callsTruncated}>
          <p class="px-3 pb-1 text-xs text-ink-muted">
            {props.step.totals
              ? t('routineRuns.truncatedOf', {
                  shown: calls().length,
                  count: tally().calls,
                })
              : t('routineRuns.truncated')}
          </p>
        </Show>
      </Card>
    </Show>
  );
}
