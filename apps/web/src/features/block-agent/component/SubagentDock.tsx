/**
 * Live Active Subagents Dock pinned right above the session composer.
 *
 * Only rendered while at least one background subagent is actively running.
 * Surfaces running subagents with live step tickers, single-line live created
 * Macro entity chips, inline quick-peek, compact `Open ↗` links, and Stop —
 * while keeping the composer completely unblocked. Vanishes cleanly as soon
 * as all running subagents finish.
 */

import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSessionActivity } from '@core/agent-session/session-activity';
import {
  artifactsToMentionMarkdown,
  filterLiveSubagentSteps,
  formatSubagentModelBadge,
  isStoppingSubagent,
  sanitizeLiveSubagentStep,
  useLiveSubagentRun,
} from '@core/agent-session/session-subagents';
import { ChatMessageMarkdown } from '@core/component/AI/component/message/ChatMessageMarkdown';
import ArrowUpRight from '@icon/system/regular/arrow-up-right.svg';
import type { SubagentRunSnapshot } from '@service-agent-harness/client';
import { Spinner, Tooltip } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Index,
  onCleanup,
  Show,
} from 'solid-js';
import { useSubagentApprovalWait } from '../primitives/subagent-approval-wait';
import { DisclosureCaret } from '../ui/DisclosureCaret';
import { TextShimmer } from '../ui/TextShimmer';
import { WorkingDots } from '../ui/WorkingDots';

export type SubagentDockProps = {
  runs: SubagentRunSnapshot[];
  readOnly?: boolean;
  onStop: (runId: string) => void;
};

/** Format elapsed seconds as `12s` or `1m 14s`. */
function formatElapsed(startedAt: string, nowMs: number): string {
  const startMs = Date.parse(startedAt);
  if (Number.isNaN(startMs)) return '';
  const totalSeconds = Math.max(0, Math.floor((nowMs - startMs) / 1000));
  if (totalSeconds < 60) return `${totalSeconds}s`;
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}m ${seconds}s`;
}

const MAX_INLINE_CHIPS = 4;

function SubagentDockRow(props: {
  runId: string;
  nowMs: number;
  peeked: boolean;
  readOnly?: boolean;
  onTogglePeek: () => void;
  onOpen: () => void;
  onStop: () => void;
}) {
  const liveRun = useLiveSubagentRun(() => props.runId);
  const activity = useSessionActivity(() => props.runId);
  const stopping = () => isStoppingSubagent(props.runId);
  const artifacts = () => liveRun()?.artifacts ?? [];
  const inlineArtifacts = createMemo(() =>
    artifacts().slice(0, MAX_INLINE_CHIPS)
  );
  const hiddenArtifactCount = () =>
    Math.max(0, artifacts().length - inlineArtifacts().length);
  const recentSteps = () => filterLiveSubagentSteps(liveRun()?.recentSteps);
  const waiting = useSubagentApprovalWait((runId) => runId === props.runId);

  const ticker = createMemo(() => {
    const run = liveRun();
    if (!run) return '';
    const wait = waiting();
    if (wait) return wait;
    const elapsed = formatElapsed(run.startedAt, props.nowMs);
    const liveLine =
      sanitizeLiveSubagentStep(activity()) ||
      sanitizeLiveSubagentStep(run.currentTool);
    const parts: string[] = [liveLine || 'Working in background'];
    if (run.toolCount > 0) {
      parts.push(run.toolCount === 1 ? '1 tool' : `${run.toolCount} tools`);
    }
    if (elapsed) parts.push(elapsed);
    return parts.join(' · ');
  });

  const inlineArtifactMentionMd = createMemo(() =>
    inlineArtifacts().length > 0
      ? artifactsToMentionMarkdown(inlineArtifacts())
      : ''
  );
  const allArtifactMentionMd = createMemo(() =>
    artifacts().length > 0 ? artifactsToMentionMarkdown(artifacts()) : ''
  );

  return (
    <Show when={liveRun()}>
      {(run) => (
        <div
          class="border-t border-edge-muted/60 first:border-t-0"
          data-testid="subagent-dock-row"
          data-run-id={props.runId}
          data-status={run().status}
          data-waiting-approval={waiting() ? '' : undefined}
        >
          <div class="group flex items-center gap-2 px-2.5 py-1.5 transition-colors hover:bg-hover/60">
            <button
              type="button"
              class="flex min-w-0 flex-1 items-center gap-2 text-left outline-none focus-visible:ring-2 focus-visible:ring-accent rounded"
              aria-expanded={props.peeked}
              onClick={() => props.onTogglePeek()}
            >
              <span class="flex size-4 shrink-0 items-center justify-center">
                <Spinner size="sm" decorative class="text-ink-muted" />
              </span>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5 min-w-0">
                  <span class="truncate text-xs font-medium text-ink">
                    {run().title}
                  </span>
                  <span class="hidden sm:inline-flex shrink-0 rounded-full bg-ink/5 px-1.5 py-px text-[10px] font-medium text-ink-extra-muted">
                    {formatSubagentModelBadge(
                      run().model,
                      run().reasoningEffort,
                      run().tier
                    )}
                  </span>
                </div>
                <div class="min-w-0 truncate text-[11px] leading-4 text-ink-muted">
                  <TextShimmer
                    text={ticker()}
                    active={!waiting()}
                    truncate
                    class="max-w-full"
                  />
                </div>
              </div>
              <DisclosureCaret open={props.peeked} />
            </button>

            <div class="flex shrink-0 items-center gap-1">
              <Tooltip label="Open subagent session" as="span">
                <button
                  type="button"
                  aria-label={`Open ${run().title}`}
                  class="inline-flex items-center gap-0.5 rounded-md px-1.5 py-0.5 text-[11px] text-ink-extra-muted transition-colors hover:bg-ink/10 hover:text-ink"
                  onClick={(event) => {
                    event.stopPropagation();
                    props.onOpen();
                  }}
                >
                  <span class="hidden sm:inline">Open</span>
                  <ArrowUpRight class="size-3" aria-hidden="true" />
                </button>
              </Tooltip>
              <Show when={!props.readOnly}>
                <Tooltip label="Stop subagent" as="span">
                  <button
                    type="button"
                    aria-label={`Stop ${run().title}`}
                    disabled={stopping()}
                    class="rounded-md border border-edge-muted bg-surface px-2 py-0.5 text-[11px] font-medium text-ink-muted transition-colors hover:border-failure/40 hover:bg-failure-bg hover:text-failure-ink disabled:opacity-50"
                    onClick={(event) => {
                      event.stopPropagation();
                      props.onStop();
                    }}
                  >
                    {stopping() ? 'Stopping…' : 'Stop'}
                  </button>
                </Tooltip>
              </Show>
            </div>
          </div>

          {/* Single-line live entity chips strip */}
          <Show when={inlineArtifactMentionMd().length > 0 && !props.peeked}>
            <div
              class="flex h-6 items-center gap-1.5 overflow-hidden px-8 pb-1 text-xs"
              data-testid="subagent-dock-artifacts"
            >
              <div class="min-w-0 flex-1 overflow-hidden whitespace-nowrap [&>div]:overflow-hidden [&_p]:m-0 [&_p]:flex [&_p]:flex-nowrap [&_p]:items-center [&_p]:gap-2 [&_p]:overflow-hidden [&_p]:whitespace-nowrap [&_p>*]:shrink-0">
                <ChatMessageMarkdown
                  text={inlineArtifactMentionMd()}
                  generating={() => false}
                />
              </div>
              <Show when={hiddenArtifactCount() > 0}>
                <button
                  type="button"
                  class="shrink-0 whitespace-nowrap rounded-full bg-ink/5 px-1.5 py-0.5 text-[10px] font-medium text-ink-muted transition-colors hover:bg-ink/10 hover:text-ink"
                  onClick={() => props.onTogglePeek()}
                >
                  +{hiddenArtifactCount()} more
                </button>
              </Show>
            </div>
          </Show>

          <Show when={props.peeked}>
            <div
              class="flex flex-col gap-2 border-t border-edge-muted/50 bg-ink/[0.02] px-3 py-2 text-xs"
              data-testid="subagent-dock-peek"
            >
              <Show
                when={recentSteps().length > 0}
                fallback={
                  <p class="text-ink-muted">
                    Working in the background. You can keep chatting — results
                    will arrive automatically.
                  </p>
                }
              >
                <ul class="flex flex-col gap-0.5 text-[11px] text-ink-muted">
                  <Index each={recentSteps()}>
                    {(step, index) => (
                      <li class="flex items-center gap-1.5 truncate">
                        <span
                          class="size-1.5 shrink-0 rounded-full"
                          classList={{
                            'bg-ink-muted': index === recentSteps().length - 1,
                            'bg-ink-disabled/50':
                              index !== recentSteps().length - 1,
                          }}
                        />
                        <span class="truncate">{step()}</span>
                      </li>
                    )}
                  </Index>
                </ul>
              </Show>

              <Show when={allArtifactMentionMd().length > 0}>
                <div
                  class="flex flex-wrap items-center gap-1.5 text-xs [&_p]:m-0 [&_p]:inline-flex [&_p]:flex-wrap [&_p]:items-center [&_p]:gap-1.5"
                  data-testid="subagent-dock-peek-artifacts"
                >
                  <ChatMessageMarkdown
                    text={allArtifactMentionMd()}
                    generating={() => false}
                  />
                </div>
              </Show>
            </div>
          </Show>
        </div>
      )}
    </Show>
  );
}

export function SubagentDock(props: SubagentDockProps) {
  const { insertSplit } = useSplitLayout();
  const [expanded, setExpanded] = createSignal(false);
  const [peekedRunId, setPeekedRunId] = createSignal<string | undefined>();
  const [nowMs, setNowMs] = createSignal(Date.now());
  // Rows show only once expanded, so the header says a run waits too.
  const waiting = useSubagentApprovalWait(() => true);

  const runningRuns = createMemo(() => {
    const list = props.runs.filter((run) => run.status === 'running');
    return [...list].sort(
      (a, b) =>
        b.startedAt.localeCompare(a.startedAt) || a.runId.localeCompare(b.runId)
    );
  });

  // Stable string-keyed ID list so `<For>` NEVER remounts row DOM nodes or
  // resets CSS animations on 1.5s poll updates.
  const runningRunIds = createMemo(
    () => runningRuns().map((run) => run.runId),
    [],
    {
      equals: (a, b) =>
        a.length === b.length && a.every((id, index) => id === b[index]),
    }
  );

  // Reset expand/peek state whenever all running subagents finish and the dock unmounts.
  createEffect(() => {
    if (runningRuns().length === 0) {
      setExpanded(false);
      setPeekedRunId(undefined);
    }
  });

  // Live 1s elapsed ticker while at least one subagent is actively running.
  createEffect(() => {
    if (runningRuns().length === 0) return;
    setNowMs(Date.now());
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    onCleanup(() => window.clearInterval(timer));
  });

  return (
    <Show when={runningRuns().length > 0}>
      <div
        class="mb-2 overflow-hidden rounded-xl border border-edge-muted bg-surface/95 shadow-xs backdrop-blur-xs"
        data-testid="subagent-dock"
        data-running-count={runningRuns().length}
      >
        <div class="flex items-center justify-between gap-2 px-2.5 py-1.5">
          <button
            type="button"
            class="flex min-w-0 flex-1 items-center gap-2 text-left outline-none focus-visible:ring-2 focus-visible:ring-accent rounded"
            aria-expanded={expanded()}
            onClick={() => setExpanded((open) => !open)}
          >
            <WorkingDots />
            <span class="min-w-0 truncate text-xs font-medium text-ink">
              <TextShimmer
                text={`${runningRuns().length} ${runningRuns().length === 1 ? 'subagent' : 'subagents'} running`}
                active
                truncate
                class="max-w-full"
              />
            </span>
            <Show when={waiting()}>
              {(wait) => (
                <span
                  class="min-w-0 truncate text-[11px] text-ink-muted"
                  data-testid="subagent-dock-waiting"
                >
                  {wait()}
                </span>
              )}
            </Show>
          </button>

          <div class="flex shrink-0 items-center gap-1">
            <button
              type="button"
              aria-label={
                expanded() ? 'Collapse subagents' : 'Expand subagents'
              }
              class="flex size-5 items-center justify-center rounded text-ink-extra-muted hover:bg-hover hover:text-ink"
              onClick={() => setExpanded((open) => !open)}
            >
              <DisclosureCaret open={expanded()} />
            </button>
          </div>
        </div>

        <Show when={expanded()}>
          <div
            class="max-h-[32dvh] overflow-y-auto overscroll-contain border-t border-edge-muted/60"
            data-testid="subagent-dock-list"
          >
            <For each={runningRunIds()}>
              {(runId) => (
                <SubagentDockRow
                  runId={runId}
                  nowMs={nowMs()}
                  peeked={peekedRunId() === runId}
                  readOnly={props.readOnly}
                  onTogglePeek={() =>
                    setPeekedRunId((current) =>
                      current === runId ? undefined : runId
                    )
                  }
                  onOpen={() => insertSplit({ type: 'agent', id: runId })}
                  onStop={() => props.onStop(runId)}
                />
              )}
            </For>
          </div>
        </Show>
      </div>
    </Show>
  );
}
