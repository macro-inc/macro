/**
 * A view is message content: the view a DisplayResults call returned, or the
 * one the harness presents for `execution.views.present`. The server decoded
 * it; the fold hands it over typed.
 */

import { ViewSkeleton } from '@app/features/dynamic-ui/components/ViewSkeleton';
import {
  useGenerativeUi,
  ViewReplyProvider,
} from '@app/features/dynamic-ui/context/generative-ui';
import { DashboardToolView } from '@app/features/dynamic-ui/DashboardToolView.lazy';
import type { View } from '@app/features/dynamic-ui/view';
import { Telemetry } from '@macro-inc/observability';
import { ErrorBoundary, type JSX, Show, Suspense } from 'solid-js';
import { useOptionalAgentSession } from '../../context/AgentSessionContext';
import { createViewReplyHost } from '../../primitives/create-view-reply-host';
import { isToolActive, ToolCard } from '../../ui';
import type { ToolCallCommon } from './shared';

export function DisplayResultsToolCall(props: {
  view: View | undefined;
  error?: string | null;
  common: ToolCallCommon;
  /** The turn that showed the view: a later prompt answers its questions. */
  turn?: number;
}) {
  const pending = () => isToolActive(props.common.status);
  const generativeUi = useGenerativeUi();
  // With generative UI on, a view still being made holds its place.
  const waiting = (): JSX.Element => (
    <Show when={generativeUi() === 'on'}>
      <ViewSkeleton />
    </Show>
  );
  const failed = () => props.common.status === 'failed' || props.error != null;
  const unavailable = () => (
    <p class="text-xs text-ink-extra-muted" role="status">
      Unable to display these results.
    </p>
  );

  return (
    <Show
      when={!failed()}
      fallback={<ToolCard title={props.common.label} status="failed" />}
    >
      <ErrorBoundary
        fallback={(err) => {
          Telemetry.error(err, { surface: 'display-results' });
          return unavailable();
        }}
      >
        <Suspense
          fallback={
            <Show
              when={!pending() && generativeUi() !== 'on'}
              fallback={waiting()}
            >
              <p class="text-xs text-ink-extra-muted">Loading results…</p>
            </Show>
          }
        >
          {/* Cards narrower than the transcript center in it; cards in a cards group stay under its title. */}
          <div class="w-full min-w-0 [&_[data-agent-card]:not([data-view-card]_*)]:mx-auto [&_[data-view-card]]:mx-auto">
            <Show
              when={!(pending() && !props.view && generativeUi() === 'on')}
              fallback={<ViewSkeleton />}
            >
              <ReplyScope turn={props.turn}>
                <DashboardToolView view={props.view} pending={pending()} />
              </ReplyScope>
            </Show>
          </div>
        </Suspense>
      </ErrorBoundary>
    </Show>
  );
}

/**
 * In a session the reader can write in, a view's questions answer the
 * agent with the reader's next prompt.
 */
function ReplyScope(props: { turn?: number; children: JSX.Element }) {
  const session = useOptionalAgentSession();
  return (
    <Show when={props.turn !== undefined && session} fallback={props.children}>
      {(current) => (
        <ViewReplyProvider
          host={createViewReplyHost(
            current(),
            () => props.turn ?? Number.POSITIVE_INFINITY
          )}
        >
          {props.children}
        </ViewReplyProvider>
      )}
    </Show>
  );
}
