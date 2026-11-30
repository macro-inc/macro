import '@app/index.css';
import { initializeLexical } from '@core/component/LexicalMarkdown/init';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { GithubPullRequestWithDetails } from '@service-storage/generated/schemas';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { PrDescription } from '../component/PrDescription';
import { SCREENSHOT_TABLE_DESCRIPTION } from './fixtures';

initializeLexical();

function Fixture() {
  document.documentElement.dataset.touchDevice = String(isTouchDevice());
  // PrDescription reads only the description.
  const pullRequest = {
    description: SCREENSHOT_TABLE_DESCRIPTION,
  } as GithubPullRequestWithDetails;
  return (
    <QueryClientProvider client={new QueryClient()}>
      <main class="h-dvh overflow-y-auto bg-page text-ink p-4 max-w-3xl">
        <PrDescription pullRequest={pullRequest} />
      </main>
    </QueryClientProvider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
