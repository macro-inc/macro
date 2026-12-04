import '@app/index.css';
import { Content } from '@app/features/channel/Message/Content';
import { MessageProvider } from '@app/features/channel/Message/context';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import type {
  OpenWithSplitOptions,
  SplitContent,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { UserContextProvider } from '@core/context/user';
import type { MessageData } from '@core/messages/types';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, For, onCleanup } from 'solid-js';
import { render } from 'solid-js/web';
import { initializeLexical } from '../../../init';
import { StaticMarkdownContext } from '../../core/StaticMarkdown';

initializeLexical();
document.documentElement.dataset.touchDevice = String(isTouchDevice());

const PERSON =
  'firstname.middlename.lastname.department@subdivision.example.com';
const COMPANY = '@subdivision.example-company-with-a-long-domain-name.com';

const contact = (info: object) =>
  `<m-contact-mention>${JSON.stringify(info)}</m-contact-mention>`;

const MESSAGES = [
  {
    label: 'Person',
    content: `Ask ${contact({ contactId: '01a239bd-1c42-7baf-8000-000000000001', name: PERSON, emailOrDomain: PERSON, isCompany: false })} about the renewal`,
  },
  {
    label: 'Company',
    content: `Loop in ${contact({ contactId: '01a239bd-1c42-7baf-8000-000000000002', name: 'Example', emailOrDomain: COMPANY, isCompany: true })} too`,
  },
  {
    label: 'Company without a domain',
    content: `Call ${contact({ contactId: '01a239bd-1c42-7baf-8000-000000000003', name: 'Harbor Supply', emailOrDomain: '', isCompany: true })} today`,
  },
  {
    // Written before contacts had CRM ids: the address stands in for one.
    label: 'Person without a CRM id',
    content: `Thank ${contact({ contactId: 'pat@example.com', name: 'Pat Lee', emailOrDomain: 'pat@example.com', isCompany: false })} for the intro`,
  },
  {
    label: 'Company without a CRM id',
    content: `Visit ${contact({ contactId: '@harbor.example', name: 'Harbor', emailOrDomain: '@harbor.example', isCompany: true })} next week`,
  },
  {
    label: 'Person not in the CRM',
    content: `Meet ${contact({ contactId: 'sam@example.com', name: 'Sam Ito', emailOrDomain: 'sam@example.com', isCompany: false })} first`,
  },
  {
    label: 'Person whose lookup fails',
    content: `Ask ${contact({ contactId: 'kai@example.com', name: 'Kai Moss', emailOrDomain: 'kai@example.com', isCompany: false })} later`,
  },
];

// Only navigation is used by this isolated decorator fixture.
setGlobalSplitManager({
  openWithSplit(content: SplitContent, options?: OpenWithSplitOptions) {
    document.getElementById('opened')!.textContent = JSON.stringify({
      ...content,
      preferNewSplit: !!options?.preferNewSplit,
    });
    return { status: 'unavailable' };
  },
} as SplitManager);

function message(id: string, content: string): MessageData {
  return {
    id,
    content,
    sender_id: 'macro|sender@example.com',
    created_at: '2026-11-13T12:00:00Z',
    updated_at: '2026-11-13T12:00:00Z',
    attachments: [],
    reactions: [],
  };
}

/** A sent message's real body, recording every height it takes from mount. */
function SentMessage(props: { label: string; content: string }) {
  const [heights, setHeights] = createSignal<number[]>([]);
  const observer = new ResizeObserver(([entry]) => {
    const height = Math.round(entry.borderBoxSize[0].blockSize);
    setHeights((prev) => (prev.at(-1) === height ? prev : [...prev, height]));
  });
  onCleanup(() => observer.disconnect());
  return (
    <section aria-label={props.label} class="space-y-1">
      <div ref={(element) => observer.observe(element)} data-testid="message">
        <MessageProvider value={() => message(props.label, props.content)}>
          <Content />
        </MessageProvider>
      </div>
      <div data-testid="height-history" class="text-xs text-ink-muted">
        {heights().join(',')}
      </div>
    </section>
  );
}

/** Channel messages in a pane as wide as `?width=` (a narrow split), or the window. */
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
              <For each={MESSAGES}>
                {(item) => (
                  <SentMessage label={item.label} content={item.content} />
                )}
              </For>
              <output id="opened" aria-label="Opened split" />
            </main>
            <UserContextProvider>
              <ToastRegion />
            </UserContextProvider>
          </StaticMarkdownContext>
        </QueryClientProvider>
      </PosthogProvider>
    </AnalyticsContextProvider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
