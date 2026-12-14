import { useSubagentApprovalWait } from '@app/features/block-agent/primitives/subagent-approval-wait';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSessionActivity } from '@core/agent-session/session-activity';
import {
  artifactsToMentionMarkdown,
  cleanSubagentMarkdown,
  DELEGATE_START_GAP_MS,
  filterLiveSubagentSteps,
  isStoppingSubagent,
  refreshSessionSubagents,
  sanitizeLiveSubagentStep,
  stopSessionSubagent,
  useLiveSubagentRun,
} from '@core/agent-session/session-subagents';
import { useSessionWorking } from '@core/agent-session/session-turn';
import { ChatMessageMarkdown } from '@core/component/AI/component/message/ChatMessageMarkdown';
import { fireAndForget } from '@core/util/fireAndForget';
import DelegateIcon from '@icon/system/regular/arrow-bend-down-right.svg';
import ArrowUpRight from '@icon/system/regular/arrow-up-right.svg';
import ChatCircle from '@icon/system/regular/chat-circle.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import Newspaper from '@icon/system/regular/newspaper.svg';
import StopIcon from '@icon/system/regular/stop.svg';
import { Button } from '@ui';
import { TruncatedText } from '@ui/components/Tooltip';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Index,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { match } from 'ts-pattern';
import { BaseTool } from './BaseTool';
import { Tool } from './Tool';
import { createToolRenderer, useToolError } from './ToolRenderer';

const MAX_FALLBACK_TITLE_CHARS = 48;

/**
 * Clean human label for a delegated run. Prefers the explicit short `title`,
 * falling back to a word-boundary ≤48 char snippet of the task.
 */
function cleanSubagentTitle(title?: string, fallbackTask?: string): string {
  const source =
    title
      ?.split('\n')
      .map((line) => line.trim())
      .find((line) => line.length > 0) ||
    fallbackTask
      ?.split('\n')
      .map((line) => line.trim())
      .find((line) => line.length > 0) ||
    'Subagent task';
  const collapsed = source.replace(/\s+/g, ' ').trim();
  if (collapsed.length <= MAX_FALLBACK_TITLE_CHARS) return collapsed;
  const slice = collapsed.slice(0, MAX_FALLBACK_TITLE_CHARS);
  const boundary = slice.lastIndexOf(' ');
  const clean =
    boundary >= 12 ? slice.slice(0, boundary).replace(/[.,:;\-]+$/, '') : slice;
  return `${clean}…`;
}

export const delegateHandler = createToolRenderer({
  name: 'Delegate',
  render: (ctx) => {
    const { insertSplit } = useSplitLayout();
    const [isExpanded, setIsExpanded] = createSignal(false);
    const [showBrief, setShowBrief] = createSignal(false);
    const error = useToolError();

    const run = () => ctx.response?.data;
    const runId = () => run()?.runId;
    const live = useLiveSubagentRun(runId);
    const activity = useSessionActivity(runId);
    const sessionWorking = useSessionWorking(runId);
    const waiting = useSubagentApprovalWait((id) => id === runId());

    const isLoading = () => !ctx.response && !error;
    const title = createMemo(() =>
      cleanSubagentTitle(
        live()?.title || run()?.title || ctx.tool.data.title,
        ctx.tool.data.task
      )
    );
    const reportedStatus = () => live()?.status ?? run()?.status;
    const sessionMoving = () => sessionWorking() || activity() !== undefined;
    // Before the subagent's session writes its first reply, the harness
    // reads its empty history as `completed`. That says nothing until the
    // session has been seen working or the run's summary has arrived, so a
    // fresh run stays running through that gap. A run older than the window
    // is history: its status stands.
    const [sawSessionMove, setSawSessionMove] = createSignal(false);
    createEffect(() => {
      if (sessionMoving()) setSawSessionMove(true);
    });
    const hasSummary = () =>
      Boolean(live()?.resultPreview) ||
      (run()?.status !== undefined &&
        run()?.status !== 'running' &&
        Boolean(run()?.result));
    const awaitingFirstMove = () =>
      reportedStatus() === 'completed' && !sawSessionMove() && !hasSummary();
    const [gapExpired, setGapExpired] = createSignal(false);
    createEffect(() => {
      if (!awaitingFirstMove() || gapExpired()) return;
      const startedAt = Date.parse(live()?.startedAt ?? '');
      const remaining = Number.isNaN(startedAt)
        ? DELEGATE_START_GAP_MS
        : startedAt + DELEGATE_START_GAP_MS - Date.now();
      if (remaining <= 0) {
        setGapExpired(true);
        return;
      }
      const timer = setTimeout(() => setGapExpired(true), remaining);
      onCleanup(() => clearTimeout(timer));
    });
    // The run's own session is the truth: the harness's run status can lag
    // it (a follow-up message restarts a finished run), so the row stays
    // running while the subagent's session is still working.
    const isRunning = () =>
      isLoading() ||
      reportedStatus() === 'running' ||
      (!error && (sessionMoving() || (awaitingFirstMove() && !gapExpired())));
    const liveArtifacts = () => live()?.artifacts ?? [];
    const liveRecentSteps = () =>
      isRunning()
        ? filterLiveSubagentSteps(live()?.recentSteps)
        : (live()?.recentSteps ?? []);

    // A row that settles picks up the run's final summary.
    createEffect(
      on(isRunning, (running, wasRunning) => {
        if (wasRunning && !running && runId()) {
          fireAndForget(
            refreshSessionSubagents(ctx.chat_id),
            'delegate-tool-row'
          );
        }
      })
    );

    const effectiveResult = createMemo(() => {
      const snapshot = live();
      const response = run();
      // A background run's response is only its "running" notice; the live
      // snapshot carries the real summary once it finishes.
      if (snapshot && snapshot.status !== 'running' && snapshot.resultPreview) {
        return cleanSubagentMarkdown(snapshot.resultPreview);
      }
      if (response?.status === 'running') {
        return undefined;
      }
      return response?.result
        ? cleanSubagentMarkdown(response.result)
        : undefined;
    });

    const artifactMentionMd = createMemo(() =>
      liveArtifacts().length > 0
        ? artifactsToMentionMarkdown(liveArtifacts())
        : ''
    );

    // The row's trailing status, as short as any other tool's. A failed
    // call's row already says Failed.
    const statusText = createMemo(() => {
      if (error) return undefined;
      if (isRunning()) {
        // A held call stops the run until the card above the composer is
        // answered.
        const wait = waiting();
        if (wait) return wait;
        const count = live()?.toolCount;
        if (count) return `${count} ${count === 1 ? 'tool' : 'tools'}`;
        return 'Running';
      }
      const status = reportedStatus();
      if (!status) return undefined;
      return match(status)
        .with('completed', () => 'Done')
        .with('failed', () => 'Failed')
        .with('cancelled', () => 'Stopped')
        .with('needs_input', () => 'Needs input')
        .with('running', () => 'Running')
        .exhaustive();
    });

    const currentStep = () =>
      isRunning() && !waiting()
        ? sanitizeLiveSubagentStep(activity()) ||
          sanitizeLiveSubagentStep(live()?.currentTool)
        : undefined;

    return (
      <BaseTool
        icon={DelegateIcon}
        renderContext={{ ...ctx.renderContext, running: isRunning() }}
        type="call"
        response={
          isExpanded() ? (
            <div
              class="flex flex-col gap-2 text-xs"
              data-testid="delegate-details"
            >
              <Show when={liveRecentSteps().length > 0 && isRunning()}>
                <ul class="flex flex-col gap-0.5 text-ink-muted">
                  <Index each={liveRecentSteps()}>
                    {(step) => <li class="truncate">{step()}</li>}
                  </Index>
                </ul>
              </Show>

              <Show when={artifactMentionMd().length > 0}>
                <div class="flex flex-wrap items-center gap-1.5 [&_p]:m-0 [&_p]:inline-flex [&_p]:flex-wrap [&_p]:items-center [&_p]:gap-1.5">
                  <ChatMessageMarkdown
                    text={artifactMentionMd()}
                    generating={() => false}
                  />
                </div>
              </Show>

              <Show when={effectiveResult()}>
                {(result) => (
                  <div class="max-h-96 overflow-y-auto overscroll-contain text-ink-subtle">
                    <ChatMessageMarkdown
                      text={result()}
                      generating={() => false}
                    />
                  </div>
                )}
              </Show>

              <Show when={showBrief()}>
                <p class="max-h-40 overflow-y-auto overscroll-contain whitespace-pre-wrap wrap-break-word text-ink-muted">
                  {ctx.tool.data.task}
                </p>
              </Show>

              <div class="flex flex-wrap items-center gap-1">
                <Show when={runId()}>
                  {(id) => (
                    <Button
                      type="button"
                      variant="ghost"
                      size="xs"
                      onClick={() => insertSplit({ type: 'agent', id: id() })}
                    >
                      Open session
                      <ArrowUpRight class="size-3" aria-hidden="true" />
                    </Button>
                  )}
                </Show>
                <Button
                  type="button"
                  variant="ghost"
                  size="xs"
                  aria-expanded={showBrief()}
                  onClick={() => setShowBrief((open) => !open)}
                >
                  {showBrief() ? 'Hide brief' : 'Show brief'}
                </Button>
                <Show when={reportedStatus() === 'running' && runId()}>
                  {(id) => (
                    <Button
                      type="button"
                      variant="danger-ghost"
                      size="xs"
                      disabled={isStoppingSubagent(id())}
                      onClick={() =>
                        fireAndForget(
                          stopSessionSubagent(ctx.chat_id, id()),
                          'delegate-tool-row'
                        )
                      }
                    >
                      {isStoppingSubagent(id()) ? 'Stopping…' : 'Stop'}
                    </Button>
                  )}
                </Show>
              </div>
            </div>
          ) : undefined
        }
      >
        <div
          class="flex min-w-0 flex-1 items-center justify-between gap-3 overflow-hidden"
          data-testid="delegate-row"
          data-run-id={runId()}
          data-status={isRunning() ? 'running' : (reportedStatus() ?? 'none')}
          data-waiting-approval={waiting() ? '' : undefined}
        >
          <TruncatedText
            class="min-w-0 flex-1"
            text={currentStep() ? `${title()} · ${currentStep()}` : title()}
          />
          <Tool.ResultToggle
            expanded={isExpanded()}
            onToggle={() => setIsExpanded((expanded) => !expanded)}
            status={statusText()}
          />
        </div>
      </BaseTool>
    );
  },
});

export const stopRunHandler = createToolRenderer({
  name: 'StopRun',
  render: (ctx) => {
    const { insertSplit } = useSplitLayout();
    const run = () => ctx.response?.data;
    const live = useLiveSubagentRun(() => ctx.tool.data.runId);
    const label = () => {
      const name = run()?.title || live()?.title;
      if (!ctx.response) {
        return name ? `Stopping ${name}…` : 'Stopping subagent…';
      }
      return name ? `Stopped ${name}` : 'Stopped subagent';
    };

    return (
      <BaseTool icon={StopIcon} renderContext={ctx.renderContext} type="call">
        <div class="flex min-w-0 flex-1 items-center justify-between gap-2 overflow-hidden">
          <span class="min-w-0 truncate">{label()}</span>
          <button
            type="button"
            class="inline-flex shrink-0 items-center gap-0.5 rounded px-1.5 py-0.5 text-[11px] text-ink-extra-muted hover:bg-hover hover:text-ink"
            onClick={() =>
              insertSplit({ type: 'agent', id: ctx.tool.data.runId })
            }
          >
            <span>Open</span>
            <ArrowUpRight class="size-3" aria-hidden="true" />
          </button>
        </div>
      </BaseTool>
    );
  },
});

export const messageRunHandler = createToolRenderer({
  name: 'MessageRun',
  render: (ctx) => {
    const [expanded, setExpanded] = createSignal(false);
    const run = () => ctx.response?.data;
    const live = useLiveSubagentRun(() => ctx.tool.data.runId);
    const label = () => {
      const name = run()?.title || live()?.title;
      if (!ctx.response) {
        return name ? `Messaging ${name}…` : 'Messaging subagent…';
      }
      return name ? `Messaged ${name}` : 'Messaged subagent';
    };

    return (
      <BaseTool
        icon={ChatCircle}
        renderContext={ctx.renderContext}
        type="call"
        response={
          <Show when={expanded()}>
            <p class="max-h-40 overflow-y-auto whitespace-pre-wrap wrap-break-word text-xs text-ink-muted">
              {ctx.tool.data.message}
            </p>
          </Show>
        }
      >
        <div class="flex min-w-0 flex-1 items-center justify-between gap-2 overflow-hidden">
          <span class="min-w-0 truncate">{label()}</span>
          <Tool.ResultToggle
            expanded={expanded()}
            onToggle={() => setExpanded((open) => !open)}
            status={
              live()?.status === 'completed'
                ? 'Done'
                : run()?.status === 'running'
                  ? 'Running'
                  : undefined
            }
          />
        </div>
      </BaseTool>
    );
  },
});

export const searchRunsHandler = createToolRenderer({
  name: 'SearchRuns',
  render: (ctx) => {
    const [expanded, setExpanded] = createSignal(false);
    const runs = () => ctx.response?.data.runs;
    return (
      <BaseTool
        icon={SearchIcon}
        renderContext={ctx.renderContext}
        type="call"
        response={
          <Show when={expanded() && runs()}>
            {(found) => (
              <div class="flex max-h-96 flex-col gap-2 overflow-auto text-xs">
                <For each={found()}>
                  {(run) => (
                    <div class="flex flex-col gap-1">
                      <span class="truncate font-medium text-ink">
                        {cleanSubagentTitle(run.title, run.task)}
                      </span>
                      <span class="text-ink-muted whitespace-pre-wrap wrap-break-word">
                        {cleanSubagentMarkdown(run.resultSnippet)}
                      </span>
                    </div>
                  )}
                </For>
              </div>
            )}
          </Show>
        }
      >
        <span class="min-w-0 flex-1 truncate">
          Search runs for “{ctx.tool.data.query}”
        </span>
        <Tool.ResultToggle
          expanded={expanded()}
          onToggle={() => setExpanded((value) => !value)}
          showToggle={!!runs()?.length}
          status={runs() ? `${runs()?.length} runs` : undefined}
        />
      </BaseTool>
    );
  },
});

export const readRunHandler = createToolRenderer({
  name: 'ReadRun',
  render: (ctx) => {
    const { insertSplit } = useSplitLayout();
    const [expanded, setExpanded] = createSignal(false);
    const transcript = () => ctx.response?.data;
    return (
      <BaseTool
        icon={Newspaper}
        renderContext={ctx.renderContext}
        type="call"
        response={
          <Show when={expanded() && transcript()}>
            {(read) => (
              <pre class="max-h-96 overflow-auto whitespace-pre-wrap wrap-break-word font-sans text-xs">
                {read().transcript}
              </pre>
            )}
          </Show>
        }
      >
        <span class="min-w-0 flex-1">Read subagent run</span>
        <button
          type="button"
          class="inline-flex shrink-0 items-center gap-0.5 rounded px-1.5 py-0.5 text-[11px] text-ink-extra-muted hover:bg-hover hover:text-ink"
          onClick={() =>
            insertSplit({ type: 'agent', id: ctx.tool.data.runId })
          }
        >
          <span>Open</span>
          <ArrowUpRight class="size-3" aria-hidden="true" />
        </button>
        <Tool.ResultToggle
          expanded={expanded()}
          onToggle={() => setExpanded((value) => !value)}
          showToggle={!!transcript()}
          status={transcript()?.truncated ? 'Truncated' : undefined}
        />
      </BaseTool>
    );
  },
});
