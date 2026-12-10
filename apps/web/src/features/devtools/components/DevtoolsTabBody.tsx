import { Telemetry } from '@macro-inc/observability';
import { Skeleton } from '@ui';
import { ErrorBoundary, Show, Suspense } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { DevtoolsTab } from '../core/tab';
import { useDevtoolsShell } from '../primitives/shell';

/**
 * One tab's content over the shell's client, as the panel and the phone
 * sheet both show it.
 */
export function DevtoolsTabBody(props: {
  tab: Pick<DevtoolsTab, 'title' | 'component'>;
}) {
  const shell = useDevtoolsShell();

  return (
    // A tab that throws must not take the app down with it.
    <ErrorBoundary
      fallback={(error) => {
        Telemetry.error(error, { surface: 'devtools' });
        return (
          <p class="p-3 text-sm text-ink-muted">
            This tab failed. The error was reported.
          </p>
        );
      }}
    >
      <Suspense
        fallback={
          <Skeleton.Root label={`Loading ${props.tab.title}`}>
            <Skeleton.Text lines={4} class="p-3" />
          </Skeleton.Root>
        }
      >
        {/* Keyed, so a tab starts again on a new client. */}
        <Show when={shell.client()} keyed>
          {(client) => (
            <Dynamic component={props.tab.component} client={client} />
          )}
        </Show>
      </Suspense>
    </ErrorBoundary>
  );
}
