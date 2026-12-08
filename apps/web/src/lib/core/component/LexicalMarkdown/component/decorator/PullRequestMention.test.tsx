import type { ForeignEntity } from '@service-storage/generated/schemas';
import { fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import type { LexicalCommand } from 'lexical';
import { createSignal, type JSX } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  openWithSplit: vi.fn(),
  openExternalUrl: vi.fn(),
  toastSuccess: vi.fn(),
  toastFailure: vi.fn(),
  writeText: vi.fn<(text: string) => Promise<void>>(),
}));

vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({
    openWithSplit: mocks.openWithSplit,
    preloadContent: vi.fn(),
  }),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: mocks.toastSuccess, failure: mocks.toastFailure },
}));
vi.mock('@core/util/url', () => ({
  openExternalUrl: mocks.openExternalUrl,
}));
vi.mock('@queries/storage/pr-mention', () => ({
  usePrMentionQuery: () => idQuery,
  usePullRequestByGithubKeyQuery: () => githubKeyQuery,
  readCachedPullRequest: () => lookup.cached,
  pullRequestLookupIsDue: () => lookup.cached === undefined,
  fetchPullRequestById: (id: string) => lookup.fetch(id),
  fetchPullRequestByGithubKey: (key: string) => lookup.fetch(key),
}));
vi.mock('@queries/auth/github-link', () => ({
  useGithubLinkStatusQuery: () => githubLinkStatusQuery,
}));
vi.mock('@core/component/HoverCard', () => ({
  HoverCard: (props: { trigger: JSX.Element }) => props.trigger,
}));
vi.mock('../../plugins', () => ({ autoRegister: vi.fn() }));
vi.mock('../../context/LexicalWrapperContext', async () => {
  const { createContext } = await import('solid-js');
  return { LexicalWrapperContext: createContext() };
});

import { KEY_ENTER_COMMAND } from 'lexical';
import { LexicalWrapperContext } from '../../context/LexicalWrapperContext';
import {
  PullRequestEntityLink,
  PullRequestMention,
  PullRequestPreviewCard,
} from './PullRequestMention';

const title = 'feat(text-paste): smart paste for GitHub pull request URLs';
const url = 'https://github.com/macro-inc/macro/pull/7956';
const pullRequest: ForeignEntity = {
  id: 'pr-1',
  foreignEntityId: 'macro-inc/macro/pull/7956',
  foreignEntitySource: 'github_pull_request',
  metadata: {
    name: title,
    owner: 'macro-inc',
    repo: 'macro',
    number: 7956,
    url,
    status: 'merged',
  },
  createdAt: '',
  updatedAt: '',
  storedForAuthEntity: '',
  storedForId: '',
};

const [resolved, setResolved] = createSignal<ForeignEntity>();
// What the opener's own lookup sees: the cache, then a request.
const lookup: {
  cached: ForeignEntity | null | undefined;
  fetch: ReturnType<
    typeof vi.fn<(key: string) => Promise<ForeignEntity | null>>
  >;
} = {
  cached: undefined,
  fetch: vi.fn<(key: string) => Promise<ForeignEntity | null>>(),
};
const [githubLinkStatus, setGithubLinkStatus] = createSignal<
  'linked' | 'unlinked' | 'reauthentication_required'
>('linked');

// Reading a pending solid-query `data` suspends the caller, so it throws here.
const idQuery = {
  get isSuccess() {
    return resolved() !== undefined;
  },
  get data() {
    const entity = resolved();
    if (!entity) throw new Error('unguarded resource read');
    return entity;
  },
};
const githubKeyQuery = {
  get isSuccess() {
    return resolved() !== undefined;
  },
  get data() {
    return resolved() ?? null;
  },
};
const githubLinkStatusQuery = {
  get isPending() {
    return false;
  },
  get data() {
    return { status: githubLinkStatus() };
  },
};

beforeEach(() => {
  setResolved(undefined);
  setGithubLinkStatus('linked');
  lookup.cached = undefined;
  lookup.fetch.mockReset();
  mocks.openWithSplit.mockReset();
  mocks.openExternalUrl.mockReset();
  mocks.toastSuccess.mockReset();
  mocks.toastFailure.mockReset();
  mocks.writeText.mockReset();
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: { writeText: mocks.writeText },
  });
});

describe('pull request mention face', () => {
  it('shows a stored label exactly as the resolved PR before its lookup settles', () => {
    const view = render(() => (
      <PullRequestMention
        id={pullRequest.id}
        label={`macro-inc/macro#7956 ${title}`}
        key="node"
        theme={{}}
      />
    ));
    const name = screen.getByText(title);
    const before = view.container.textContent;
    expect(before).toBe(`${title} #7956`);

    setResolved(pullRequest);

    expect(view.container.textContent).toBe(before);
    expect(screen.getByText(title)).toBe(name);
  });

  it('truncates only the title so a long one never wraps or hides the number', () => {
    setResolved(pullRequest);
    render(() => (
      <PullRequestMention id={pullRequest.id} key="node" theme={{}} />
    ));
    const name = screen.getByText(title);
    expect(name.classList.contains('truncate')).toBe(true);
    expect(name.closest('[data-pr-mention]')?.textContent).toContain('#7956');
    expect(name.textContent).not.toContain('#7956');
  });

  it('reserves the title width for an agent-written URL mention until and after it resolves', () => {
    const view = render(() => (
      <>
        <PullRequestMention id="" url={url} label="" key="agent" theme={{}} />
        <PullRequestMention
          id={pullRequest.id}
          label={`macro-inc/macro#7956 ${title}`}
          key="composed"
          theme={{}}
        />
      </>
    ));
    const [agentWritten, composed] =
      view.container.querySelectorAll('[data-pr-mention]');
    expect(agentWritten.textContent).toBe('macro-inc/macro#7956');
    expect(agentWritten.classList.contains('w-[32em]')).toBe(true);
    expect(composed.classList.contains('w-[32em]')).toBe(false);

    setResolved(pullRequest);

    expect(agentWritten.textContent).toBe(`${title} #7956`);
    expect(agentWritten.classList.contains('w-[32em]')).toBe(true);
  });

  it('renders as a plain link when GitHub is not linked', () => {
    setGithubLinkStatus('unlinked');

    const view = render(() => (
      <PullRequestMention
        id=""
        url={url}
        label="macro-inc/macro#7956"
        key="node"
        theme={{}}
      />
    ));

    const link = screen.getByRole('link');
    expect(link.getAttribute('href')).toBe(url);
    expect(link.getAttribute('target')).toBe('_blank');
    expect(link.textContent).toBe('macro-inc/macro#7956');
    expect(view.container.querySelector('[data-pr-mention]')).toBeNull();
  });

  it('renders as a plain link when GitHub reauthentication is required', () => {
    setGithubLinkStatus('reauthentication_required');

    const view = render(() => (
      <PullRequestMention
        id=""
        url={url}
        label="macro-inc/macro#7956"
        key="node"
        theme={{}}
      />
    ));

    const link = screen.getByRole('link');
    expect(link.getAttribute('href')).toBe(url);
    expect(view.container.querySelector('[data-pr-mention]')).toBeNull();
  });

  it('renders as fancy mention when GitHub is linked', () => {
    setGithubLinkStatus('linked');

    const view = render(() => (
      <PullRequestMention
        id=""
        url={url}
        label="macro-inc/macro#7956"
        key="node"
        theme={{}}
      />
    ));

    const mention = view.container.querySelector('[data-pr-mention]');
    expect(mention).not.toBeNull();
    expect(screen.queryByRole('link')).toBeNull();
  });

  it('renders as a plain link when GitHub is unlinked even with a nonempty id', () => {
    setGithubLinkStatus('unlinked');

    const view = render(() => (
      <PullRequestMention
        id={pullRequest.id}
        url={url}
        label="macro-inc/macro#7956"
        key="node"
        theme={{}}
      />
    ));

    const link = screen.getByRole('link');
    expect(link.getAttribute('href')).toBe(url);
    expect(view.container.querySelector('[data-pr-mention]')).toBeNull();
  });

  it('opens the GitHub URL on Enter when GitHub is unlinked and the mention has an id', () => {
    setGithubLinkStatus('unlinked');
    setResolved(pullRequest);
    type EnterHandler = (event: KeyboardEvent | null) => boolean;
    let enterHandler: EnterHandler | undefined;
    const editor = {
      registerCommand: <T,>(
        command: LexicalCommand<T>,
        handler: (payload: T) => boolean
      ) => {
        if (command === KEY_ENTER_COMMAND) {
          enterHandler = handler as EnterHandler;
        }
        return () => {};
      },
    };
    const selection = {
      type: 'node' as const,
      nodeKeys: new Set(['node']),
    };

    render(() => (
      <LexicalWrapperContext.Provider
        value={{
          type: 'markdown',
          owner: null,
          plugins: {} as never,
          editor: editor as never,
          cleanup: () => {},
          isInteractable: () => true,
          selection: selection as never,
        }}
      >
        <PullRequestMention
          id={pullRequest.id}
          url={url}
          label="macro-inc/macro#7956"
          key="node"
          theme={{}}
        />
      </LexicalWrapperContext.Provider>
    ));

    expect(enterHandler).toBeDefined();
    expect(enterHandler?.(null)).toBe(true);
    expect(mocks.openExternalUrl).toHaveBeenCalledWith(url);
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
  });
});

describe('opening a pull request', () => {
  it('opens a synced mention in its PR view beside the conversation', () => {
    setResolved(pullRequest);
    render(() => (
      <PullRequestMention id={pullRequest.id} url={url} key="node" theme={{}} />
    ));

    fireEvent.click(screen.getByText(title));

    expect(mocks.openWithSplit).toHaveBeenCalledWith(
      { type: 'pr', id: pullRequest.id },
      { preferNewSplit: true }
    );
    expect(mocks.openExternalUrl).not.toHaveBeenCalled();
  });

  it('opens an agent-written URL mention in its PR view once Macro has synced it', () => {
    setResolved(pullRequest);
    render(() => <PullRequestMention id="" url={url} key="node" theme={{}} />);

    fireEvent.click(screen.getByText(title));

    expect(mocks.openWithSplit).toHaveBeenCalledWith(
      { type: 'pr', id: pullRequest.id },
      { preferNewSplit: true }
    );
    expect(mocks.openExternalUrl).not.toHaveBeenCalled();
  });

  it('opens a mention Macro has not synced on GitHub', () => {
    lookup.cached = null;
    render(() => <PullRequestMention id="" url={url} key="node" theme={{}} />);

    fireEvent.click(screen.getByText('macro-inc/macro#7956'));

    expect(mocks.openExternalUrl).toHaveBeenCalledWith(url);
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
  });

  it('opens an unsettled URL mention on GitHub at once and starts its lookup', () => {
    lookup.fetch.mockResolvedValue(pullRequest);
    render(() => <PullRequestMention id="" url={url} key="node" theme={{}} />);

    fireEvent.click(screen.getByText('macro-inc/macro#7956'));

    expect(mocks.openExternalUrl).toHaveBeenCalledWith(url);
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
    expect(lookup.fetch).toHaveBeenCalledWith('macro-inc/macro/pull/7956');
  });

  it('opens a mention on GitHub when this viewer cannot read the synced PR', () => {
    lookup.cached = null;
    render(() => (
      <PullRequestMention id={pullRequest.id} url={url} key="node" theme={{}} />
    ));

    fireEvent.click(screen.getByText('macro-inc/macro#7956'));

    expect(mocks.openExternalUrl).toHaveBeenCalledWith(url);
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
  });

  it('opens an id-only mention in its PR view before its lookup settles', () => {
    render(() => (
      <PullRequestMention
        id={pullRequest.id}
        label="macro-inc/macro#7956"
        key="node"
        theme={{}}
      />
    ));

    fireEvent.click(screen.getByText('macro-inc/macro#7956'));

    expect(mocks.openWithSplit).toHaveBeenCalledWith(
      { type: 'pr', id: pullRequest.id },
      { preferNewSplit: true }
    );
    expect(mocks.openExternalUrl).not.toHaveBeenCalled();
  });

  it('opens a mention with a Macro id in its PR view before its lookup settles', () => {
    render(() => (
      <PullRequestMention id={pullRequest.id} url={url} key="node" theme={{}} />
    ));

    fireEvent.click(screen.getByText('macro-inc/macro#7956'));

    expect(mocks.openWithSplit).toHaveBeenCalledWith(
      { type: 'pr', id: pullRequest.id },
      { preferNewSplit: true }
    );
    expect(mocks.openExternalUrl).not.toHaveBeenCalled();
  });

  it('opens a synced PR on GitHub on Cmd-click', () => {
    render(() => <PullRequestEntityLink entity={pullRequest} />);

    fireEvent.click(screen.getByRole('button'), { metaKey: true });

    expect(mocks.openExternalUrl).toHaveBeenCalledWith(url);
    expect(mocks.openWithSplit).not.toHaveBeenCalled();
  });

  it('opens a PR entity link in its PR view even when it has a GitHub URL', () => {
    render(() => <PullRequestEntityLink entity={pullRequest} />);

    fireEvent.click(screen.getByRole('button'));

    expect(mocks.openWithSplit).toHaveBeenCalledWith(
      { type: 'pr', id: pullRequest.id },
      { preferNewSplit: true }
    );
    expect(mocks.openExternalUrl).not.toHaveBeenCalled();
  });
});

describe('pull request preview card', () => {
  it('goes to the pull request on GitHub', () => {
    setResolved(pullRequest);
    render(() => <PullRequestPreviewCard id={pullRequest.id} />);
    const link = screen.getByRole('link', { name: 'Open on GitHub' });
    expect(link.getAttribute('href')).toBe(url);
    expect(link.getAttribute('target')).toBe('_blank');
  });

  it('copies the GitHub link and confirms it in place', async () => {
    mocks.writeText.mockResolvedValue(undefined);
    setResolved(pullRequest);
    render(() => <PullRequestPreviewCard id={pullRequest.id} />);

    const copy = screen.getByRole('button', { name: 'Copy GitHub Link' });
    fireEvent.click(copy);

    await waitFor(() =>
      expect(copy.querySelector('[data-copy-feedback]')).not.toBeNull()
    );
    expect(mocks.writeText).toHaveBeenCalledWith(url);
    expect(mocks.toastSuccess).not.toHaveBeenCalled();
    expect(mocks.toastFailure).not.toHaveBeenCalled();
  });

  it('reports a copy the clipboard refuses', async () => {
    mocks.writeText.mockRejectedValue(new Error('denied'));
    setResolved(pullRequest);
    render(() => <PullRequestPreviewCard id={pullRequest.id} />);

    fireEvent.click(screen.getByRole('button', { name: 'Copy GitHub Link' }));

    await waitFor(() =>
      expect(mocks.toastFailure).toHaveBeenCalledWith(
        'Could not copy GitHub link'
      )
    );
    expect(mocks.toastSuccess).not.toHaveBeenCalled();
  });
});
