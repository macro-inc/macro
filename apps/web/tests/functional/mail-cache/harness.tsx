import { QueryClientProvider } from '@tanstack/solid-query';
import { stringifyDocument } from '@urql/core';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { cacheSessionGeneration } from '../../../src/lib/graphql-cache/session-generation';
import {
  emailFolderWrite,
  holdEmailRestore,
} from '../../../src/lib/queries/email/trash-visibility';
import { createSoupLiveQuery } from '../../../src/lib/queries/soup/graphql/create-soup-live-query';
import {
  SoupDocument,
  SoupMailBackfillDocument,
} from '../../../src/lib/service-clients/service-storage/graphql/generated/graphql';
import {
  CACHED_IDS,
  id,
  input,
  type MailTab,
  response,
  SERVER_IDS,
  VIEWER,
} from './fixtures';
import * as runtime from './runtime';
import {
  cacheErrors,
  holdLocalReads,
  host,
  pendingWrites,
  releaseLocalReads,
} from './runtime';

const container = document.querySelector<HTMLDivElement>('#app')!;
const timeline: Array<{ ids: string[]; source: string | null }> = [];
let recording = false;
function recordRows() {
  if (!recording) return;
  const ids = [
    ...container.querySelectorAll<HTMLElement>('[data-thread-id]'),
  ].map((row) => row.dataset.threadId!);
  const previous = timeline.at(-1);
  if (previous && JSON.stringify(previous.ids) === JSON.stringify(ids)) return;
  timeline.push({
    ids,
    source:
      container.querySelector('#mail-list')?.getAttribute('data-source') ??
      null,
  });
}
const observer = new MutationObserver(recordRows);
observer.observe(container, {
  childList: true,
  subtree: true,
  attributes: true,
});

const restores = new Map<number, ReturnType<typeof holdEmailRestore>>();
function startRestore(n: number) {
  const write = emailFolderWrite();
  write.enqueued(crypto.randomUUID());
  restores.get(n)?.release();
  restores.set(n, holdEmailRestore(write, [id(n)], [], host));
}

const api = {
  holdLocalReads,
  releaseLocalReads,
  startRestore,
  startRecording() {
    timeline.length = 0;
    recording = true;
    recordRows();
  },
  captureRecording() {
    recordRows();
    return {
      timeline: structuredClone(timeline),
      cacheErrors: [...cacheErrors],
    };
  },
  stopRecording() {
    const result = api.captureRecording();
    recording = false;
    return result;
  },
};
declare global {
  interface Window {
    mailFlicker: typeof api;
  }
}
window.mailFlicker = api;

function MailList(props: { tab: MailTab }) {
  const source = createSoupLiveQuery(
    () => input(props.tab),
    () => ({}),
    {},
    runtime
  );
  const phase = () => {
    if (source.cachedMail()) return 'local';
    if (!source.isFetching() && pendingWrites() === 0) return 'network';
    return 'pending';
  };
  return (
    <section
      id="mail-list"
      data-tab={props.tab}
      data-source={phase()}
      data-pending-writes={pendingWrites()}
      data-cache-maintained={source.cacheMaintained()}
      aria-busy={source.isLoading()}
    >
      <p role="status">{source.error()?.message ?? phase()}</p>
      <ol>
        <For each={source.data()}>
          {(thread) => (
            <li data-thread-id={thread.id}>
              {'displayName' in thread ? thread.displayName : thread.name}
            </li>
          )}
        </For>
      </ol>
    </section>
  );
}

function App() {
  const [tab, setTab] = createSignal<MailTab>(
    new URLSearchParams(location.search).get('tab') === 'signal'
      ? 'signal'
      : 'noise'
  );
  const navigate = (next: MailTab) => {
    if (next === 'noise') holdLocalReads();
    else releaseLocalReads();
    setTab(next);
  };
  return (
    <>
      <h1>Mail cache/network flicker regression</h1>
      <p>
        Real Soup query source, normalized exchange, and worker/WASM/OPFS cache.
      </p>
      <button onClick={() => navigate('drafts')}>Drafts</button>
      <button onClick={() => navigate('signal')}>Inbox</button>
      <button onClick={() => navigate('noise')}>Noise</button>
      <Show when={tab()} keyed>
        {(current) => <MailList tab={current} />}
      </Show>
    </>
  );
}

const parameters = new URLSearchParams(location.search);
if (!host.authority) throw new Error('Fixture cache owner is unavailable');
const generation = (await host.authority.current()).generation;
cacheSessionGeneration.initialize(generation);
if (parameters.get('seed') !== 'false') {
  // Backfill establishes Mail coverage; the list query also owns its stamps.
  for (const [document, operationName] of [
    [SoupMailBackfillDocument, 'SoupMailBackfill'],
    [SoupDocument, 'Soup'],
  ] as const)
    await host.writeQuery({
      generation,
      query: stringifyDocument(document),
      operationName,
      variables: { input: { initial: { ...input('noise'), expand: true } } },
      data: response(
        parameters.get('seed') === 'server' ? SERVER_IDS : CACHED_IDS
      ),
      identity: VIEWER,
    });
}
if (parameters.get('restore') === '18') startRestore(18);
const dispose = render(
  () => (
    <QueryClientProvider client={runtime.queryClient}>
      <App />
    </QueryClientProvider>
  ),
  container
);
window.addEventListener(
  'pagehide',
  () => {
    observer.disconnect();
    for (const restore of restores.values()) restore.release();
    dispose();
    host.dispose();
  },
  { once: true }
);
