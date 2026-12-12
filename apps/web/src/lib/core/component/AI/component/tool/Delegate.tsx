import { useSubagentApprovalWait } from '@app/features/block-agent/primitives/subagent-approval-wait';
import { DisclosureCaret } from '@app/features/block-agent/ui/DisclosureCaret';
import { TextShimmer } from '@app/features/block-agent/ui/TextShimmer';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useSessionActivity } from '@core/agent-session/session-activity';
import {
  artifactsToMentionMarkdown,
  cleanSubagentMarkdown,
  filterLiveSubagentSteps,
  formatSubagentModelBadge,
  isStoppingSubagent,
  sanitizeLiveSubagentStep,
  stopSessionSubagent,
  useLiveSubagentRun,
} from '@core/agent-session/session-subagents';
import { ChatMessageMarkdown } from '@core/component/AI/component/message/ChatMessageMarkdown';
import { fireAndForget } from '@core/util/fireAndForget';
import CheckCircle from '@icon/system/fill/check-circle-fill.svg';
import WarningCircle from '@icon/system/fill/warning-circle-fill.svg';
import ArrowUpRight from '@icon/system/regular/arrow-up-right.svg';
import ChatCircle from '@icon/system/regular/chat-circle.svg';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import Newspaper from '@icon/system/regular/newspaper.svg';
import StarIcon from '@icon/system/regular/sparkle.svg';
import { Spinner } from '@ui/components/Spinner';
import { Tooltip, TruncatedText } from '@ui/components/Tooltip';
import type { JSX } from 'solid-js';
import { createMemo, createSignal, For, Index, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { BaseTool } from './BaseTool';
import { Tool } from './Tool';
import { createToolRenderer, useToolError } from './ToolRenderer';

const MAX_FALLBACK_TITLE_CHARS = 48;
const MAX_INLINE_CHIPS = 4;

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

/** Single-line plain text snippet for the fixed-height card footer when no chips exist. */
function plainPreviewLine(markdown?: string): string {
  if (!markdown) return '';
  const line = markdown
    .replace(/<m-[a-z-]+>[\s\S]*?<\/m-[a-z-]+>/g, '')
    .split('\n')
    .map((l) =>
      l
        .replace(/^#+\s*/, '')
        .replace(/^[-*]\s*/, '')
        .replace(/[*_`]/g, '')
        .trim()
    )
    .find((l) => l.length > 0);
  return line ?? '';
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
    const waiting = useSubagentApprovalWait((id) => id === runId());

    const isLoading = () => !ctx.response && !error;
    const title = createMemo(() =>
      cleanSubagentTitle(
        live()?.title || run()?.title || ctx.tool.data.title,
        ctx.tool.data.task
      )
    );
    const effectiveMode = () =>
      live()?.mode ?? run()?.mode ?? ctx.tool.data.mode ?? 'passive';
    const effectiveStatus = () => live()?.status ?? run()?.status;
    const effectiveModel = () => live()?.model ?? run()?.model;
    const effectiveTier = () =>
      live()?.tier ?? run()?.tier ?? ctx.tool.data.tier;
    const effectiveEffort = () =>
      live()?.reasoningEffort ?? run()?.reasoningEffort;
    const modelBadge = () =>
      formatSubagentModelBadge(
        effectiveModel(),
        effectiveEffort(),
        effectiveTier()
      );
    const isRunning = () => isLoading() || effectiveStatus() === 'running';
    const liveArtifacts = () => live()?.artifacts ?? [];
    const inlineArtifacts = createMemo(() =>
      liveArtifacts().slice(0, MAX_INLINE_CHIPS)
    );
    const hiddenArtifactCount = () =>
      Math.max(0, liveArtifacts().length - inlineArtifacts().length);
    const liveRecentSteps = () =>
      isRunning()
        ? filterLiveSubagentSteps(live()?.recentSteps)
        : (live()?.recentSteps ?? []);

    const effectiveResult = createMemo(() => {
      const snapshot = live();
      const response = run();
      // Upgrade in-place once a background run finishes so the card shows its
      // real summary instead of the initial "Running now" notice.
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

    const inlineArtifactMentionMd = createMemo(() =>
      inlineArtifacts().length > 0
        ? artifactsToMentionMarkdown(inlineArtifacts())
        : ''
    );
    const allArtifactMentionMd = createMemo(() =>
      liveArtifacts().length > 0
        ? artifactsToMentionMarkdown(liveArtifacts())
        : ''
    );
    const footerFallbackText = createMemo(() => {
      if (isRunning()) {
        const latest = liveRecentSteps().at(-1);
        return latest || 'Working through workspace items…';
      }
      const preview = plainPreviewLine(effectiveResult());
      if (preview) return preview;
      if (effectiveStatus() === 'cancelled') return 'Stopped';
      if (effectiveStatus() === 'failed' || error) return 'Could not complete';
      return 'Completed';
    });

    const isActiveCard = () =>
      effectiveMode() === 'active' ||
      effectiveStatus() === 'running' ||
      !ctx.renderContext.grouped;

    // Single authoritative status line for the card subtitle.
    const statusText = createMemo(() => {
      if (isLoading()) {
        return effectiveMode() === 'active' ? 'Starting…' : 'Checking…';
      }
      if (error) return 'Failed';
      const status = effectiveStatus();
      if (!status) return 'No result';
      if (status === 'running') {
        // A held call stops the run until the card above the composer is
        // answered, so it replaces the step ticker.
        const wait = waiting();
        if (wait) return wait;
        const snapshot = live();
        const liveLine =
          sanitizeLiveSubagentStep(activity()) ||
          sanitizeLiveSubagentStep(snapshot?.currentTool);
        if (liveLine) {
          return snapshot?.toolCount
            ? `${liveLine} · ${snapshot.toolCount} ${snapshot.toolCount === 1 ? 'tool' : 'tools'}`
            : liveLine;
        }
        return snapshot?.toolCount
          ? `Working · ${snapshot.toolCount} ${snapshot.toolCount === 1 ? 'tool' : 'tools'}`
          : 'Working in background';
      }
      return match(status)
        .with('completed', () => 'Done')
        .with('failed', () => 'Failed')
        .with('cancelled', () => 'Stopped')
        .with('needs_input', () => 'Needs input')
        .exhaustive();
    });

    const PassiveIcon = (props: JSX.SvgSVGAttributes<SVGSVGElement>) => (
      <StarIcon {...props} />
    );

    const ExpandedDetails = () => (
      <div class="flex flex-col gap-2 text-xs">
        <Show when={liveRecentSteps().length > 0 && isRunning()}>
          <ul class="flex flex-col gap-0.5 text-[11px] text-ink-muted">
            <Index each={liveRecentSteps()}>
              {(step, index) => (
                <li class="flex items-center gap-1.5 truncate">
                  <span
                    class="size-1.5 shrink-0 rounded-full"
                    classList={{
                      'bg-ink-muted': index === liveRecentSteps().length - 1,
                      'bg-ink-disabled/50':
                        index !== liveRecentSteps().length - 1,
                    }}
                  />
                  <span class="truncate">{step()}</span>
                </li>
              )}
            </Index>
          </ul>
        </Show>

        <Show when={allArtifactMentionMd().length > 0}>
          <div class="flex flex-wrap items-center gap-1.5 text-xs [&_p]:m-0 [&_p]:inline-flex [&_p]:flex-wrap [&_p]:items-center [&_p]:gap-1.5">
            <ChatMessageMarkdown
              text={allArtifactMentionMd()}
              generating={() => false}
            />
          </div>
        </Show>

        <Show when={effectiveResult()}>
          {(result) => (
            <div class="max-h-96 overflow-y-auto overscroll-contain text-ink-subtle">
              <ChatMessageMarkdown text={result()} generating={() => false} />
            </div>
          )}
        </Show>

        <div class="flex flex-wrap items-center justify-between gap-2 border-t border-edge-muted/60 pt-1.5">
          <button
            type="button"
            class="inline-flex items-center gap-1 text-[11px] text-ink-extra-muted hover:text-ink-muted"
            aria-expanded={showBrief()}
            onClick={() => setShowBrief((open) => !open)}
          >
            <DisclosureCaret open={showBrief()} />
            <span>
              {showBrief() ? 'Hide brief' : 'Details & brief'}
              {` · ${modelBadge()}`}
            </span>
          </button>
        </div>

        <Show when={showBrief()}>
          <p class="max-h-40 overflow-y-auto overscroll-contain rounded-md bg-ink/[0.03] px-2.5 py-2 text-[11px] leading-relaxed text-ink-muted whitespace-pre-wrap wrap-break-word">
            {ctx.tool.data.task}
          </p>
        </Show>
      </div>
    );

    return (
      <Show
        when={isActiveCard()}
        fallback={
          <BaseTool
            icon={PassiveIcon}
            renderContext={ctx.renderContext}
            type="call"
            response={isExpanded() ? <ExpandedDetails /> : undefined}
          >
            <div
              class="flex min-w-0 flex-1 items-center justify-between gap-3 overflow-hidden"
              data-testid="delegate-passive-row"
            >
              <TruncatedText class="min-w-0 flex-1" text={title()} />
              <Tool.ResultToggle
                expanded={isExpanded()}
                onToggle={() => setIsExpanded((expanded) => !expanded)}
                status={statusText()}
              />
            </div>
          </BaseTool>
        }
      >
        <div
          class="my-1 overflow-hidden rounded-xl border border-edge-muted bg-surface/90 shadow-2xs transition-colors"
          data-testid="delegate-active-card"
          data-run-id={runId()}
          data-status={effectiveStatus() ?? 'loading'}
          data-waiting-approval={waiting() ? '' : undefined}
        >
          <div class="flex items-center gap-2 px-3 py-2">
            <button
              type="button"
              class="flex min-w-0 flex-1 items-center gap-2.5 text-left outline-none focus-visible:ring-2 focus-visible:ring-accent rounded"
              aria-expanded={isExpanded()}
              onClick={() => setIsExpanded((expanded) => !expanded)}
            >
              <span class="flex size-4 shrink-0 items-center justify-center">
                <Show
                  when={isRunning()}
                  fallback={
                    <Show
                      when={effectiveStatus() === 'completed'}
                      fallback={
                        <Show
                          when={
                            effectiveStatus() === 'failed' ||
                            effectiveStatus() === 'needs_input' ||
                            Boolean(error)
                          }
                          fallback={
                            <span
                              class="size-2 rounded-[2px] bg-ink-disabled"
                              aria-hidden="true"
                            />
                          }
                        >
                          <WarningCircle
                            class="size-3.5 text-failure"
                            aria-hidden="true"
                          />
                        </Show>
                      }
                    >
                      <CheckCircle
                        class="size-3.5 text-success"
                        aria-hidden="true"
                      />
                    </Show>
                  }
                >
                  <Spinner size="sm" decorative class="text-ink-muted" />
                </Show>
              </span>

              <div class="min-w-0 flex-1">
                <div class="flex h-5 items-center gap-1.5 min-w-0">
                  <span class="truncate text-sm leading-5 font-medium text-ink">
                    {title()}
                  </span>
                  <span class="hidden sm:inline-flex shrink-0 rounded-full bg-ink/5 px-1.5 py-px text-[10px] font-medium text-ink-extra-muted">
                    {modelBadge()}
                  </span>
                </div>
                <div class="flex h-4 items-center min-w-0 truncate text-xs leading-4 text-ink-muted">
                  <TextShimmer
                    text={statusText()}
                    active={isRunning() && !waiting()}
                    truncate
                    class="max-w-full"
                  />
                </div>
              </div>
              <DisclosureCaret open={isExpanded()} />
            </button>

            <div class="flex shrink-0 items-center gap-1">
              <Show when={runId()}>
                {(id) => (
                  <Tooltip label="Open subagent session" as="span">
                    <button
                      type="button"
                      aria-label={`Open ${title()}`}
                      class="inline-flex items-center gap-0.5 rounded-md px-1.5 py-0.5 text-[11px] text-ink-extra-muted transition-colors hover:bg-ink/10 hover:text-ink"
                      onClick={(event) => {
                        event.stopPropagation();
                        insertSplit({ type: 'agent', id: id() });
                      }}
                    >
                      <span class="hidden sm:inline">Open</span>
                      <ArrowUpRight class="size-3" aria-hidden="true" />
                    </button>
                  </Tooltip>
                )}
              </Show>
              <Show when={effectiveStatus() === 'running' && runId()}>
                {(id) => (
                  <Tooltip label="Stop subagent" as="span">
                    <button
                      type="button"
                      aria-label={`Stop ${title()}`}
                      disabled={isStoppingSubagent(id())}
                      class="rounded-md border border-edge-muted bg-surface px-2 py-0.5 text-[11px] font-medium text-ink-muted transition-colors hover:border-failure/40 hover:bg-failure-bg hover:text-failure-ink disabled:opacity-50"
                      onClick={(event) => {
                        event.stopPropagation();
                        fireAndForget(
                          stopSessionSubagent(ctx.chat_id, id()),
                          'delegate-card'
                        );
                      }}
                    >
                      {isStoppingSubagent(id()) ? 'Stopping…' : 'Stop'}
                    </button>
                  </Tooltip>
                )}
              </Show>
            </div>
          </div>

          {/* Fixed-height single-line footer slot pre-reserved from start to prevent height jump */}
          <div
            class="flex h-7 items-center gap-1.5 overflow-hidden border-t border-edge-muted/50 px-3 text-xs"
            data-testid="delegate-card-footer"
          >
            <Show
              when={inlineArtifactMentionMd().length > 0}
              fallback={
                <span class="min-w-0 flex-1 truncate text-[11px] leading-4 text-ink-extra-muted">
                  {footerFallbackText()}
                </span>
              }
            >
              <div
                class="min-w-0 flex-1 overflow-hidden whitespace-nowrap [&>div]:overflow-hidden [&_p]:m-0 [&_p]:flex [&_p]:flex-nowrap [&_p]:items-center [&_p]:gap-2 [&_p]:overflow-hidden [&_p]:whitespace-nowrap [&_p>*]:shrink-0"
                data-testid="delegate-card-artifacts"
              >
                <ChatMessageMarkdown
                  text={inlineArtifactMentionMd()}
                  generating={() => false}
                />
              </div>
              <Show when={hiddenArtifactCount() > 0}>
                <button
                  type="button"
                  class="shrink-0 whitespace-nowrap rounded-full bg-ink/5 px-1.5 py-0.5 text-[10px] font-medium text-ink-muted transition-colors hover:bg-ink/10 hover:text-ink"
                  onClick={() => setIsExpanded(true)}
                >
                  +{hiddenArtifactCount()} more
                </button>
              </Show>
            </Show>
          </div>

          <Show when={isExpanded()}>
            <div class="border-t border-edge-muted/60 bg-ink/[0.015] px-3 py-2.5">
              <ExpandedDetails />
            </div>
          </Show>
        </div>
      </Show>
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
      <BaseTool icon={StarIcon} renderContext={ctx.renderContext} type="call">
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
