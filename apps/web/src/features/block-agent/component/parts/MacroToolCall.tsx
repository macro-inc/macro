/**
 * A Macro tool the fold recognized by name — reached over Macro's MCP
 * server, or called natively by Macro's own agent.
 *
 * Successful calls reuse their registered result renderer and its disclosure.
 * Running, failed, and stopped calls reuse the same renderer without a result,
 * so they keep the tool's own label and icon: a running row shimmers, a failed
 * one offers the tool's reason, and a stopped one says so.
 * Calls whose arguments do not fit the tool, or that have no renderer, keep a
 * summary-only row.
 * Only registered result renderers supply disclosures; raw payloads stay hidden.
 */

import {
  hasToolRenderer,
  RenderTool,
} from '@core/component/AI/component/tool/handler';
import { parseLegacyGeneratedImage } from '@core/component/AI/component/tool/legacy-generated-image';
import type { ToolDetail } from '@service-agent-fold/generated/types';
import {
  deserializeToolCall,
  deserializeToolResponse,
  type NamedTool,
  type ToolName,
} from '@service-cognition/generated/tools/tool';
import { Spinner } from '@ui/components/Spinner';
import { createMemo, ErrorBoundary, type JSX, Show, Suspense } from 'solid-js';
import { isToolActive, ToolCard } from '../../ui';
import { TextShimmer } from '../../ui/TextShimmer';
import type { ToolCallCommon, ToolCallContext } from './shared';

type MacroDetail = Extract<ToolDetail, { kind: 'macro' }>;
type ToolResponse = NamedTool<ToolName, 'response'>;

export function MacroToolCall(props: {
  detail: MacroDetail;
  common: ToolCallCommon;
  grouped?: boolean;
  context: ToolCallContext;
}): JSX.Element {
  const response = createMemo(() =>
    deserializeToolResponse({
      id: props.common.id,
      name: props.common.label,
      json: props.detail.output,
    }).unwrapOr(undefined)
  );
  const legacyImage = createMemo(() =>
    parseLegacyGeneratedImage(props.common.label, props.detail.output)
  );
  const call = createMemo(() =>
    deserializeToolCall({
      id: props.common.id,
      name: props.common.label,
      json: props.detail.input,
    }).unwrapOr(undefined)
  );
  // The renderer parses its arguments once; a running call's can still be
  // replaced (a harness may send `{}` before the real input), so it remounts
  // when their content changes.
  const inputKey = createMemo(() => JSON.stringify(props.detail.input));
  const subtitle = () => {
    const input = call()?.data;
    if (input && 'query' in input && typeof input.query === 'string') {
      return input.query;
    }
    if (input && 'url' in input && typeof input.url === 'string') {
      return input.url;
    }
    if (
      (props.common.label === 'SearchSkills' ||
        props.common.label === 'NameSearch') &&
      input &&
      'name' in input &&
      typeof input.name === 'string'
    ) {
      return input.name;
    }
    return undefined;
  };
  const error = () => props.detail.error ?? responseError(response());
  const failure = () => props.common.status === 'failed' || error() != null;
  const running = () => isToolActive(props.common.status);
  const streamingSubagentLabel = () => {
    if (!running()) return undefined;
    const label = props.common.label;
    if (label !== 'Delegate' && label !== 'StopRun' && label !== 'MessageRun') {
      return undefined;
    }
    if (label === 'Delegate') {
      const title = extractPartialTitle(props.detail.input);
      return title ? title : 'Starting subagent';
    }
    if (label === 'StopRun') return 'Stopping subagent';
    return 'Messaging subagent';
  };

  const fallback = () => (
    <Show
      when={streamingSubagentLabel()}
      fallback={
        <ToolCard
          title={props.common.label}
          subtitle={subtitle()}
          status={props.common.status}
          trailing={
            props.common.trailing ??
            (!failure() && props.common.status === 'completed'
              ? resultSummary(response())
              : undefined)
          }
        />
      }
    >
      {(label) => (
        <Show
          when={props.common.label === 'Delegate'}
          fallback={
            <div
              class="flex min-h-9 items-center gap-2 rounded-lg border border-edge-muted/60 bg-surface/60 px-3 py-1.5 text-xs text-ink-muted"
              data-testid="delegate-preparing-row"
            >
              <Spinner size="sm" decorative class="text-ink-muted" />
              <span class="min-w-0 truncate magic-chip-shimmer">{label()}</span>
            </div>
          }
        >
          {/* Matches Delegate.tsx's 82px card skeleton (52px header + 28px footer + 2px borders) to avoid height jump while args stream. */}
          <div
            class="my-1 min-h-[82px] overflow-hidden rounded-xl border border-edge-muted bg-surface/90 shadow-2xs"
            data-testid="delegate-preparing-row"
          >
            <div class="flex items-center gap-2.5 px-3 py-2">
              <span class="flex size-4 shrink-0 items-center justify-center">
                <Spinner size="sm" decorative class="text-ink-muted" />
              </span>
              <div class="min-w-0 flex-1">
                <div class="flex h-5 min-w-0 items-center gap-1.5">
                  <span class="truncate text-sm leading-5 font-medium text-ink">
                    {label()}
                  </span>
                </div>
                <div class="flex h-4 min-w-0 items-center truncate text-xs leading-4 text-ink-muted">
                  <TextShimmer
                    text="Starting…"
                    active
                    truncate
                    class="max-w-full"
                  />
                </div>
              </div>
            </div>
            <div class="flex h-7 items-center overflow-hidden border-t border-edge-muted/50 px-3 text-xs">
              <span class="min-w-0 flex-1 truncate text-[11px] leading-4 text-ink-extra-muted">
                Working through workspace items…
              </span>
            </div>
          </div>
        </Show>
      )}
    </Show>
  );
  const canRenderResults = () =>
    props.common.status === 'completed' &&
    !props.common.unsuccessful &&
    props.common.trailing == null &&
    !failure() &&
    (response() !== undefined || legacyImage() !== undefined);
  const canRenderFailure = () =>
    (props.common.status === 'completed' || props.common.status === 'failed') &&
    failure();
  const showsResult = () => !running() && !props.common.stopped && !failure();

  return (
    <Show
      when={
        (canRenderResults() ||
          canRenderFailure() ||
          running() ||
          props.common.stopped) &&
        call() !== undefined &&
        hasToolRenderer(props.common.label)
      }
      fallback={fallback()}
    >
      <Show when={inputKey()} keyed>
        <ErrorBoundary fallback={fallback()}>
          <Suspense fallback={fallback()}>
            <RenderTool
              tool_id={props.common.id}
              name={props.common.label}
              json={props.detail.input}
              response={
                showsResult()
                  ? { json: props.detail.output, name: props.common.label }
                  : undefined
              }
              error={failure() ? error() : undefined}
              stopped={props.common.stopped}
              chat_id={props.context.sessionId}
              message_id={props.context.messageId}
              part_index={props.context.partIndex}
              isComplete={!running()}
              renderContext={{
                renderContext: {
                  isStreaming: running(),
                  grouped: props.grouped ?? true,
                  followedBy: props.context.followedBy,
                },
              }}
            />
          </Suspense>
        </ErrorBoundary>
      </Show>
    </Show>
  );
}

/** Counts come from schema-validated results, never prose or input guesses. */
function resultSummary(response: ToolResponse | undefined): string | undefined {
  if (!response) return undefined;
  const data = response.data;
  if (typeof data !== 'object' || data === null) return undefined;
  if ('results' in data && Array.isArray(data.results)) {
    const additional =
      'additional_matches' in data && Array.isArray(data.additional_matches)
        ? data.additional_matches.length
        : 0;
    const count = data.results.length + additional;
    return `${count} ${count === 1 ? 'result' : 'results'}`;
  }
  if ('items' in data && Array.isArray(data.items)) {
    return `${data.items.length} ${data.items.length === 1 ? 'item' : 'items'}`;
  }
  return undefined;
}

function responseError(response: ToolResponse | undefined): string | undefined {
  if (!response) return undefined;
  const data = response.data;
  if (typeof data !== 'object' || data === null) return undefined;
  if ('success' in data && data.success === false) {
    return 'message' in data && typeof data.message === 'string'
      ? data.message || 'The tool did not succeed.'
      : 'The tool did not succeed.';
  }
  return undefined;
}

/** Pull a partial `title` out of streaming `Delegate` arguments before full schema parse succeeds. */
function extractPartialTitle(input: unknown): string | undefined {
  if (input && typeof input === 'object' && 'title' in input) {
    const raw = (input as { title?: unknown }).title;
    if (typeof raw === 'string') {
      const cleaned = raw.replace(/\s+/g, ' ').trim();
      if (cleaned.length > 0) return cleaned.slice(0, 48);
    }
  }
  if (typeof input === 'string') {
    const match = /"title"\s*:\s*"([^"\\]{2,48})/.exec(input);
    if (match?.[1]) {
      const cleaned = match[1].replace(/\s+/g, ' ').trim();
      if (cleaned.length > 0) return cleaned;
    }
  }
  return undefined;
}
