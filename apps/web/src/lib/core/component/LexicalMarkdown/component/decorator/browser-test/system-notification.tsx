import '@app/index.css';
import { TextPart } from '@app/features/block-agent/component/parts/TextPart';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { For, onCleanup } from 'solid-js';
import { render } from 'solid-js/web';
import { initializeLexical } from '../../../init';
import { StaticMarkdownContext } from '../../core/StaticMarkdown';
import CODERABBIT from './system-notification-coderabbit.md?raw';

initializeLexical();
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const CI = `<system_notification source="github" repo="github.com/macro-inc/macro" commit="ca515d369476de0a33eef36b21724175e2f6bed3" branch="feature/settings-shortcuts" conclusion="success" checks="27" subscriptionId="sub_7a13" subscriptionType="github:ci:branch">
All 27 CI checks completed without failures.
</system_notification>`;

const NOTIFICATIONS = [
  { label: 'Pull request comment', text: CODERABBIT },
  { label: 'CI result', text: CI },
];

/**
 * Event notifications as an agent transcript renders them (the real
 * `TextPart`), in a pane as wide as `?width=` (a narrow split), or the window.
 */
function Fixture() {
  const width = new URLSearchParams(location.search).get('width');
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  onCleanup(() => client.clear());
  return (
    <AnalyticsContextProvider>
      <PosthogProvider>
        <QueryClientProvider client={client}>
          <StaticMarkdownContext>
            <main
              data-testid="pane"
              class="bg-page text-ink h-dvh overflow-auto p-4 space-y-6"
              style={{ width: width ? `${width}px` : undefined }}
            >
              <For each={NOTIFICATIONS}>
                {(item) => (
                  <section aria-label={item.label}>
                    <TextPart text={item.text} />
                  </section>
                )}
              </For>
            </main>
          </StaticMarkdownContext>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
