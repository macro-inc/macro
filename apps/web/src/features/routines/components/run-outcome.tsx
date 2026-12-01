import { t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import XIcon from '@icon/system/regular/x.svg';
import { For, Match, Show, Switch } from 'solid-js';
import type { HistoryRecord } from '../core/history';
import { callErrorLine, failurePoint, runActions } from '../core/run-summary';
import { runOutcome } from '../core/step-history';
import { actionText, callFailureText, skipBody } from './run-text';

/** Why a run failed: the error, the step it stopped at, and the call that failed it. */
function RunFailure(props: {
  record: HistoryRecord;
  stepTitle: (index: number) => string;
}) {
  const point = () => failurePoint(props.record);
  const message = () =>
    point()?.step.error ?? props.record.error ?? t('routineRuns.runFailed');
  const where = () => {
    const failed = point();
    if (!failed)
      // A run from before steps were recorded failed in its Ask AI step.
      return props.record.steps || !props.record.resource
        ? [t('routineRuns.failureBeforeSteps')]
        : [];
    const call = failed.call;
    return [
      t('routineRuns.failureAtStep', {
        step: failed.index + 1,
        title: props.stepTitle(failed.index),
      }),
      ...(call && failed.step.kind === 'code'
        ? [
            t('routineRuns.failureAtCall', {
              index: call.index + 1,
              total: failed.step.calls.length,
              label: call.call.label,
              status: callFailureText(call.call.status),
            }),
          ]
        : []),
    ];
  };
  // The call's own error, unless the step's error already says it.
  const callError = () => {
    const error = point()?.call?.call.error;
    const line = error && callErrorLine(error);
    return line && !message().includes(error.message ?? line)
      ? line
      : undefined;
  };
  return (
    <div
      role="alert"
      class="grid min-w-0 gap-1 rounded-xl border border-failure/30 bg-failure-bg px-4 py-3"
    >
      <p class="flex min-w-0 select-text gap-2 text-sm font-medium text-failure">
        <XIcon class="mt-0.5 size-3.5 shrink-0" />
        <span class="min-w-0 break-words">{message()}</span>
      </p>
      <Show when={where().length}>
        <p class="pl-5.5 text-sm text-ink-muted">{where().join(' ')}</p>
      </Show>
      <Show when={callError()}>
        {(line) => (
          <p class="select-text break-words pl-5.5 font-mono text-xs text-failure">
            {line()}
          </p>
        )}
      </Show>
    </div>
  );
}

/**
 * How a run turned out, before its steps: what it changed, why it failed,
 * or why it didn't act.
 */
export function RunOutcome(props: {
  record: HistoryRecord;
  /** A step's name, by its index in the run. */
  stepTitle: (index: number) => string;
}) {
  const actions = () => runActions(props.record);
  return (
    <Switch>
      <Match when={runOutcome(props.record) === 'failed'}>
        <RunFailure record={props.record} stepTitle={props.stepTitle} />
      </Match>
      <Match when={props.record.skipped}>
        {(skip) => (
          <div class="grid gap-1 text-sm">
            <p class="text-ink-muted">{skipBody(skip())}</p>
            <Show when={skip().reason === 'unavailable' && props.record.error}>
              {(error) => (
                <p class="select-text break-words text-failure">{error()}</p>
              )}
            </Show>
          </div>
        )}
      </Match>
      <Match when={runOutcome(props.record) === 'nothing'}>
        <p class="text-sm text-ink-muted">{t('routineRuns.nothingBody')}</p>
      </Match>
      <Match when={runOutcome(props.record) === 'stopped'}>
        <p class="text-sm text-ink-muted">{t('routineRuns.stoppedBody')}</p>
      </Match>
      <Match when={runOutcome(props.record) === 'running'}>
        <p class="text-sm text-ink-muted">{t('routineRuns.runningBody')}</p>
      </Match>
      <Match when={actions().length}>
        <section aria-label={t('routineRuns.whatItDid')} class="grid gap-2">
          <h3 class="text-xs font-medium text-ink-muted">
            {t('routineRuns.whatItDid')}
          </h3>
          <ul class="grid gap-1.5">
            <For each={actions()}>
              {(action) => (
                <li class="flex min-w-0 items-start gap-2.5 text-sm text-ink">
                  <CheckIcon class="mt-0.5 size-3.5 shrink-0 text-success" />
                  <span class="min-w-0 break-words">{actionText(action)}</span>
                </li>
              )}
            </For>
          </ul>
        </section>
      </Match>
    </Switch>
  );
}
