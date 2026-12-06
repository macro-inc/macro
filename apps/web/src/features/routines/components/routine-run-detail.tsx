import { t } from '@app/lib/i18n';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Card, cn } from '@ui';
import { For, Index, type JSX, Match, Show, Switch } from 'solid-js';
import type { CreatedRoutine, HistoryRecord } from '../core/history';
import type { StepDraft } from '../core/routine-steps';
import { type RunStepView, runSteps, stepTitle } from '../core/run-summary';
import { AskAiStep } from './ask-ai-step';
import { CodeStepCalls } from './code-step-calls';
import { RunHeader } from './run-header';
import { RunOutcome } from './run-outcome';
import { formatDuration } from './run-text';
import { StepOutput } from './step-output';

function stepKind(view: RunStepView): 'code' | 'agent' {
  return view.kind === 'ran' ? view.step.kind : view.planned.kind;
}

/** A step's name: its title in the configuration the run used, else its kind. */
function stepName(view: RunStepView): string {
  const kind = stepKind(view);
  return (
    stepTitle(view, kind) ??
    (kind === 'agent' ? t('routineRuns.askAi') : t('routineRuns.runCode'))
  );
}

/** Where a step sits in the run: its number, or how it ended when that matters. */
function StepMarker(props: { view: RunStepView }) {
  const failed = () => props.view.kind === 'ran' && props.view.step.error;
  return (
    <span class="flex h-5 items-center justify-center text-xs tabular-nums text-ink-muted">
      <Switch fallback={props.view.index + 1}>
        <Match when={failed()}>
          <XIcon class="size-3.5 text-failure" />
          <span class="sr-only">{props.view.index + 1}</span>
        </Match>
        <Match when={props.view.kind === 'notRun'}>
          <span
            aria-hidden="true"
            class="size-2 rounded-full border border-ink-extra-muted"
          />
          <span class="sr-only">{props.view.index + 1}</span>
        </Match>
      </Switch>
    </span>
  );
}

/** One step of a run: what it was, how it ended, and what it did. */
function RunStepItem(props: {
  view: RunStepView;
  onOpenConversation?: () => void;
  onOpenConversationInSplit?: () => void;
}) {
  const kind = () => stepKind(props.view);
  const ran = () => (props.view.kind === 'ran' ? props.view.step : undefined);
  const code = () => {
    const step = ran();
    return step?.kind === 'code' ? step : undefined;
  };
  const agent = () => {
    const step = ran();
    return step?.kind === 'agent' ? step : undefined;
  };
  const meta = () => {
    // An untitled step is already named by its kind.
    const parts = stepTitle(props.view, kind())
      ? [kind() === 'agent' ? t('routineRuns.askAi') : t('routineRuns.code')]
      : [];
    const took = ran()?.durationMs;
    if (took !== undefined) parts.push(formatDuration(took));
    if (props.view.kind === 'notRun') parts.push(t('routineRuns.didntRun'));
    else if (ran()?.error) parts.push(t('routineRuns.stepFailed'));
    return parts.join(' · ');
  };
  return (
    <li class="grid grid-cols-[1.25rem_minmax(0,1fr)] gap-x-3 gap-y-2 py-3">
      <StepMarker view={props.view} />
      <div class="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-0.5">
        <Show when={kind() === 'agent'}>
          <SparkleIcon class="size-3.5 shrink-0 self-center text-accent-ink" />
        </Show>
        <span
          class={cn(
            'min-w-0 break-words text-sm font-medium',
            props.view.kind === 'notRun' ? 'text-ink-muted' : 'text-ink'
          )}
        >
          {stepName(props.view)}
        </span>
        <Show when={meta()}>
          <span class="text-xs text-ink-muted">{meta()}</span>
        </Show>
      </div>
      <Switch>
        <Match when={code()}>
          {(step) => (
            <div class="col-start-2 grid min-w-0 gap-3">
              <Show when={step().error}>
                {(error) => (
                  <p class="select-text break-words text-xs text-failure">
                    {error()}
                  </p>
                )}
              </Show>
              <Show when={step().output !== undefined}>
                <StepOutput output={step().output} />
              </Show>
              <Show when={step().calls.length}>
                <CodeStepCalls step={step()} />
              </Show>
            </div>
          )}
        </Match>
        <Match when={agent()}>
          {(step) => (
            <div class="col-start-2 min-w-0">
              <AskAiStep
                error={step().error}
                reply={step().reply}
                toolCalls={step().toolCalls}
                changes={step().changes}
                onOpenConversation={props.onOpenConversation}
                onOpenConversationInSplit={props.onOpenConversationInSplit}
              />
            </div>
          )}
        </Match>
      </Switch>
    </li>
  );
}

/** The routines a run created, each a card that opens it. */
function CreatedRoutines(props: {
  routines: CreatedRoutine[];
  onOpenRoutine?: (id: string) => void;
}) {
  return (
    <section aria-label={t('routineRuns.createdHeading')} class="grid gap-2">
      <h3 class="text-xs font-medium text-ink-muted">
        {t('routineRuns.createdHeading')}
      </h3>
      <ul class="grid gap-2">
        <For each={props.routines}>
          {(routine) => (
            <li>
              <Card variant="raised">
                <button
                  type="button"
                  disabled={!props.onOpenRoutine}
                  class="flex w-full min-w-0 items-center gap-3 rounded-[inherit] px-4 py-3 text-left text-sm font-medium text-ink not-touch:enabled:hover:overlay-hover"
                  onClick={() => props.onOpenRoutine?.(routine.id)}
                >
                  <span class="min-w-0 flex-1 truncate">{routine.name}</span>
                  <CaretRightIcon class="size-4 shrink-0 text-ink-muted" />
                </button>
              </Card>
            </li>
          )}
        </For>
      </ul>
    </section>
  );
}

/**
 * What one run of a routine did: how it turned out, then each step with its
 * calls folded, and the routines it created.
 */
export function RunDetail(props: {
  record: HistoryRecord;
  /** Absent while it loads. */
  title?: string;
  /** The steps of the configuration the run used, when the routine still has it. */
  planned?: StepDraft[];
  /** What started the run, when, and since when; absent for older runs. */
  startLine?: string;
  /** Opens the item the run's event was about, when the app can. */
  onOpenItem?: () => void;
  /** Opens the run's agent conversation. */
  onOpenConversation?: () => void;
  /** Opens it in a new split, where there are splits. */
  onOpenConversationInSplit?: () => void;
  /** Opens a routine the run created. */
  onOpenRoutine?: (id: string) => void;
  /** At the end of the header's top line, such as what the run spent on AI. */
  headerAside?: JSX.Element;
}) {
  const steps = () => runSteps(props.record, props.planned);
  const titleAt = (index: number) => {
    const view = steps().find((each) => each.index === index);
    return view ? stepName(view) : t('routineRuns.runCode');
  };
  return (
    <section
      aria-label={t('routineRuns.detailsLabel')}
      class="mx-auto flex w-full min-w-0 max-w-3xl flex-col gap-6 px-7 py-5 @max-[720px]/runs:px-4"
    >
      <RunHeader
        record={props.record}
        title={props.title}
        startLine={props.startLine}
        onOpenItem={props.onOpenItem}
        aside={props.headerAside}
      />
      <RunOutcome record={props.record} stepTitle={titleAt} />
      <Show when={steps().length}>
        <section aria-label={t('routineRuns.stepsHeading')} class="grid">
          <h3 class="pb-2 text-xs font-medium text-ink-muted">
            {t('routineRuns.stepsHeading')}
          </h3>
          <ol class="flex flex-col divide-y divide-edge-muted border-t border-edge-muted">
            {/* By position, so a refetch keeps each step's open calls. */}
            <Index each={steps()}>
              {(view) => (
                <RunStepItem
                  view={view()}
                  onOpenConversation={props.onOpenConversation}
                  onOpenConversationInSplit={props.onOpenConversationInSplit}
                />
              )}
            </Index>
          </ol>
        </section>
      </Show>
      <Show when={props.record.created?.length ? props.record.created : false}>
        {(created) => (
          <CreatedRoutines
            routines={created()}
            onOpenRoutine={props.onOpenRoutine}
          />
        )}
      </Show>
    </section>
  );
}
