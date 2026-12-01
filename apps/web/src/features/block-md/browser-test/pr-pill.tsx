import '@app/index.css';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { GithubPullRequest } from '@service-storage/generated/schemas';
import { render } from 'solid-js/web';
import { PullRequestPill } from '../component/InlineTaskGithubPullRequests';

const PULL_REQUEST: GithubPullRequest = {
  additions: 1284,
  deletions: 317,
  displayName: 'example-org/example-repo#1234',
  foreignEntityId: 'pr-fixture',
  githubKey: 'example-org/example-repo/pull/1234',
  name: 'fix(tasks): keep the selected view when the list refreshes',
  number: 1234,
  owner: 'example-org',
  repo: 'example-repo',
  status: 'open',
  url: 'https://github.com/example-org/example-repo/pull/1234',
};

applyTheme('Macro Light');
document.documentElement.dataset.touchDevice = String(isTouchDevice());

render(
  () => (
    <div class="px-6 pt-6">
      <div class="mx-auto min-w-0 max-w-3xl">
        <div class="flex flex-row flex-wrap items-center gap-2 text-sm">
          <PullRequestPill pr={PULL_REQUEST} />
        </div>
      </div>
    </div>
  ),
  document.getElementById('root')!
);
