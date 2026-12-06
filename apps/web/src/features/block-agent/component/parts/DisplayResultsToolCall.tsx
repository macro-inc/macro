/**
 * A view is message content: the view a DisplayResults call returned, or the
 * one the harness presents for `execution.views.present`. The server decoded
 * it; the fold hands it over typed.
 */

import { DashboardToolView } from '@app/features/dynamic-ui/DashboardToolView.lazy';
import type { View } from '@app/features/dynamic-ui/view';
import { Telemetry } from '@macro-inc/observability';
import { Skeleton } from '@ui/components/Skeleton';
import { ErrorBoundary, Show, Suspense } from 'solid-js';
import { isToolActive, ToolCard } from '../../ui';
import type { ToolCallCommon } from './shared';

export function DisplayResultsToolCall(props: {
  view: View | undefined;
  error?: string | null;
  common: ToolCallCommon;
}) {
  const pending = () => isToolActive(props.common.status);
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
            <Show when={!pending()}>
              <Skeleton.Root label="Loading results" class="w-full">
                <Skeleton.Box radius="xl" class="h-40 w-full" />
              </Skeleton.Root>
            </Show>
          }
        >
          {/* Cards narrower than the transcript center in it; cards in a cards group stay under its title. */}
          <div class="w-full min-w-0 [&_[data-agent-card]:not([data-view-card]_*)]:mx-auto [&_[data-view-card]]:mx-auto">
            <DashboardToolView view={props.view} pending={pending()} />
          </div>
        </Suspense>
      </ErrorBoundary>
    </Show>
  );
}
