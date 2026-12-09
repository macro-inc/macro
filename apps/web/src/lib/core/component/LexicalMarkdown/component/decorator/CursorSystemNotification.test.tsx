/**
 * @vitest-environment jsdom
 */

import { queryClient } from '@queries/client';
import { pullRequestMentionKeys } from '@queries/storage/keys';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import { fireEvent, render } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  CursorSystemNotification,
  conclusionTone,
  conclusionWord,
  decodeNotificationText,
  details,
  eventLabel,
  kindLabel,
  notificationMarkdown,
  senderLabel,
  sourceLabel,
} from './CursorSystemNotification';

const mocks = vi.hoisted(() => ({
  openExternalUrl: vi.fn(),
  routerOpen: vi.fn(),
  navigatePane: vi.fn(),
}));
vi.mock('@core/util/url', () => ({ openExternalUrl: mocks.openExternalUrl }));
// The PR chip opens through the split router, as other Macro items do.
vi.mock('@app/lib/split-router', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useOptionalSplitRouter: () => ({
    open: mocks.routerOpen,
    navigatePane: mocks.navigatePane,
    preload: vi.fn(),
  }),
}));

const ci = {
  key: 'k',
  theme: {},
  source: 'github',
  text: 'All 27 CI checks completed without failures.',
  attributes: {
    repo: 'github.com/macro-inc/macro',
    commit: 'ca515d369476de0a33eef36b21724175e2f6bed3',
    branch: 'cursor/settings-menu-search-1f17',
    conclusion: 'success',
    checks: '27',
    subscriptionId: 'sub_7a13eaab-eee7-4339-a8d3-31c3182150b2',
    subscriptionType: 'github:ci:branch',
  },
};

beforeEach(() => {
  mocks.openExternalUrl.mockReset();
  mocks.routerOpen.mockReset();
  mocks.navigatePane.mockReset();
  // jsdom has no layout; the body's overflow check is covered in the browser suite.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
  queryClient.clear();
});

describe('CursorSystemNotification', () => {
  it('reads a CI result as a GitHub card with its summary and a pass pill', () => {
    const view = render(() => <CursorSystemNotification {...ci} />);
    const card = view.getByRole('region', { name: 'GitHub notification' });
    expect(card.textContent).toContain('GitHub');
    expect(card.textContent).toContain('CI checks');
    expect(card.textContent).toContain(
      'All 27 CI checks completed without failures.'
    );
    expect(card.querySelector('[data-tone]')?.getAttribute('data-tone')).toBe(
      'success'
    );
    expect(card.textContent).toContain('Success');
  });

  it('shows the repository, branch, short commit and check count, and hides the subscription id', () => {
    const view = render(() => <CursorSystemNotification {...ci} />);
    const card = view.getByRole('region');
    expect(card.textContent).toContain('macro-inc/macro');
    expect(card.textContent).toContain('cursor/settings-menu-search-1f17');
    expect(card.textContent).toContain('ca515d3');
    expect(card.textContent).not.toContain(
      'ca515d369476de0a33eef36b21724175e2f6bed3'
    );
    expect(card.textContent).toContain('27 checks');
    expect(card.textContent).not.toContain('sub_7a13eaab');
    expect(card.textContent).not.toContain('github:ci:branch');
  });

  it('opens the commit on GitHub from its chip', () => {
    const view = render(() => <CursorSystemNotification {...ci} />);
    fireEvent.click(view.getByText('ca515d3'));
    expect(mocks.openExternalUrl).toHaveBeenCalledWith(
      'https://github.com/macro-inc/macro/commit/ca515d369476de0a33eef36b21724175e2f6bed3'
    );
    fireEvent.click(view.getByText('macro-inc/macro'));
    expect(mocks.openExternalUrl).toHaveBeenCalledWith(
      'https://github.com/macro-inc/macro'
    );
  });

  it('lists attributes it has no face for as name: value chips', () => {
    const view = render(() => (
      <CursorSystemNotification
        key="k"
        theme={{}}
        source="linear"
        text="Issue moved to In Progress."
        attributes={{
          issue: 'MAC-123',
          subscriptionType: 'linear:issue',
          subscriptionId: 'sub_x',
        }}
      />
    ));
    const card = view.getByRole('region', { name: 'Linear notification' });
    expect(card.textContent).toContain('Issue update');
    expect(card.textContent).toContain('issue: MAC-123');
    expect(card.textContent).not.toContain('sub_x');
    expect(card.querySelector('[data-tone]')).toBeNull();
  });

  it.each([
    'javascript:alert(1)',
    'javascript://example.com/%0aalert(1)',
    'data:text/html,<script>alert(1)</script>',
    'file:///etc/passwd',
    'https://',
  ])('does not render actionable links for %s', (url) => {
    const view = render(() => (
      <CursorSystemNotification
        {...ci}
        attributes={{ repo: url, commit: ci.attributes.commit, url }}
      />
    ));
    expect(view.queryAllByRole('link')).toHaveLength(0);
    fireEvent.click(view.getByText('ca515d3'));
    expect(mocks.openExternalUrl).not.toHaveBeenCalled();
    expect(
      details({ repository: url, link: url, sha: ci.attributes.commit }).every(
        (detail) => detail.href === undefined
      )
    ).toBe(true);
  });

  it.each(['http://example.com/event', 'https://example.com/event'])(
    'opens an HTTP event link: %s',
    (url) => {
      const view = render(() => (
        <CursorSystemNotification {...ci} attributes={{ link: url }} />
      ));
      fireEvent.click(view.getByRole('link', { name: 'Open' }));
      expect(mocks.openExternalUrl).toHaveBeenCalledWith(url);
    }
  );
});

const prComment = {
  key: 'k',
  theme: {},
  source: 'github',
  text: [
    '&lt;!-- coderabbit-ai-generated:v1 --&gt;',
    '',
    '&gt; Currently processing new changes in this PR.',
    '',
    '&lt;details&gt;',
    '&lt;summary&gt;&lt;strong&gt;Review info&lt;/strong&gt;&lt;/summary&gt;',
    '',
    '- **Review profile**: CHILL',
    '',
    '&lt;/details&gt;',
  ].join('\n'),
  attributes: {
    pr: 'https://github.com/macro-inc/macro/pull/13199',
    action: 'created',
    sender: 'coderabbitai[bot]',
    commentUrl:
      'https://github.com/macro-inc/macro/pull/13199#issuecomment-7358301410',
    subscriptionId: 'sub_24131954',
    subscriptionType: 'github:pull_request:pr',
  },
};

describe('a pull request comment', () => {
  it('names the event and who raised it, and keeps bookkeeping out of the chips', () => {
    const view = render(() => <CursorSystemNotification {...prComment} />);
    const card = view.getByRole('region', { name: 'GitHub notification' });
    expect(card.textContent).toContain('Pull request comment');
    expect(card.textContent).toContain('coderabbitai');
    expect(card.textContent).not.toContain('coderabbitai[bot]');
    expect(card.textContent).not.toContain('Pull request pr');
    for (const name of ['pr:', 'action:', 'sender:', 'commentUrl:']) {
      expect(card.textContent).not.toContain(name);
    }
    expect(card.querySelector('[data-tone]')).toBeNull();
  });

  const prKey = pullRequestMentionKeys.byGithubKey(
    'macro-inc/macro/pull/13199'
  ).queryKey;

  it('opens the pull request and the comment from their chips', () => {
    // Macro has not synced this pull request: it opens on GitHub.
    queryClient.setQueryData(prKey, null);
    const view = render(() => <CursorSystemNotification {...prComment} />);
    fireEvent.click(view.getByText('#13199'));
    expect(mocks.openExternalUrl).toHaveBeenCalledWith(
      'https://github.com/macro-inc/macro/pull/13199'
    );
    fireEvent.click(view.getByRole('link', { name: 'Open' }));
    expect(mocks.openExternalUrl).toHaveBeenCalledWith(
      prComment.attributes.commentUrl
    );
  });

  it('opens a pull request Macro has synced in its PR view, not on GitHub', () => {
    const synced: ForeignEntity = {
      id: 'pr-13199',
      foreignEntityId: 'macro-inc/macro/pull/13199',
      foreignEntitySource: 'github_pull_request',
      metadata: { url: prComment.attributes.pr },
      createdAt: '',
      updatedAt: '',
      storedForAuthEntity: '',
      storedForId: '',
    };
    queryClient.setQueryData(prKey, synced);
    const view = render(() => <CursorSystemNotification {...prComment} />);
    const chip = view.getByRole('button', { name: '#13199' });
    // A button, not a GitHub link: it opens as other Macro items do.
    expect(chip.getAttribute('href')).toBeNull();
    fireEvent.click(chip);
    expect(mocks.routerOpen).toHaveBeenCalledWith(
      {
        location: {
          route: {
            matches: [
              expect.anything(),
              { id: 'pr-detail', params: { foreignEntityId: 'pr-13199' } },
            ],
          },
        },
      },
      expect.objectContaining({ newPane: true }),
      expect.anything()
    );
    expect(mocks.openExternalUrl).not.toHaveBeenCalled();

    // Cmd-click is the router's too (its tab middleware), never GitHub.
    fireEvent.click(chip, { metaKey: true });
    expect(mocks.routerOpen).toHaveBeenCalledTimes(2);
    expect(mocks.openExternalUrl).not.toHaveBeenCalled();
  });

  it('decodes the escaped body and cleans it as the PR block cleans comments', () => {
    const markdown = notificationMarkdown(prComment.text);
    expect(markdown).not.toContain('&lt;');
    expect(markdown).not.toContain('<!--');
    expect(markdown).toContain(
      '> Currently processing new changes in this PR.'
    );
    expect(markdown).toContain('<details>');
    expect(markdown).toContain('Review info');
    expect(markdown).toContain('**Review profile**: CHILL');
  });

  it('decodes entities in one pass, keeping what the author escaped', () => {
    expect(decodeNotificationText('a &amp;lt; b &amp; c &quot;d&#39;')).toBe(
      `a &lt; b & c "d'`
    );
  });

  it('keeps a non-GitHub body as plain text', () => {
    const view = render(() => (
      <CursorSystemNotification
        key="k"
        theme={{}}
        source="slack"
        text="*not bold* &lt;m-user-mention&gt;x&lt;/m-user-mention&gt;"
        attributes={{ subscriptionType: 'slack:thread' }}
      />
    ));
    const body = view.container.querySelector('[data-notification-body]');
    expect(body?.textContent).toBe(
      '*not bold* <m-user-mention>x</m-user-mention>'
    );
  });
});

describe('labels', () => {
  it('names known sources and title-cases the rest', () => {
    expect(sourceLabel('github')).toBe('GitHub');
    expect(sourceLabel('slack')).toBe('Slack');
    expect(sourceLabel('jira')).toBe('Jira');
    expect(sourceLabel('')).toBe('System');
  });

  it('reads a subscription type as words', () => {
    expect(kindLabel('github:ci:branch')).toBe('CI checks');
    expect(kindLabel('slack:thread')).toBe('Thread reply');
    expect(kindLabel('timer')).toBe('Timer');
    expect(kindLabel('github:release_published')).toBe('Release published');
    expect(kindLabel('github:pr')).toBe('Pull request');
    expect(kindLabel('github:pull_request:pr')).toBe('Pull request');
    expect(kindLabel(undefined)).toBe('Notification');
  });

  it('sharpens a pull request event to a comment when it points at one', () => {
    expect(eventLabel(prComment.attributes)).toBe('Pull request comment');
    expect(eventLabel({ subscriptionType: 'github:pull_request:pr' })).toBe(
      'Pull request'
    );
    expect(eventLabel({ subscriptionType: 'github:ci:branch' })).toBe(
      'CI checks'
    );
  });

  it('shows a GitHub sender as GitHub shows the login', () => {
    expect(senderLabel('github', { sender: 'coderabbitai[bot]' })).toBe(
      'coderabbitai'
    );
    expect(senderLabel('slack', { sender: 'someone[bot]' })).toBe(
      'someone[bot]'
    );
    expect(senderLabel('github', {})).toBeUndefined();
  });

  it('counts an action as a status only when it says more than "new"', () => {
    expect(conclusionWord({ action: 'created' })).toBeUndefined();
    expect(conclusionWord({ action: 'opened' })).toBeUndefined();
    expect(conclusionWord({ action: 'closed' })).toBe('closed');
    expect(conclusionWord({ action: 'closed', conclusion: 'merged' })).toBe(
      'merged'
    );
  });

  it('colours a conclusion by outcome', () => {
    expect(conclusionTone('success')).toBe('success');
    expect(conclusionTone('failure')).toBe('failure');
    expect(conclusionTone('timed_out')).toBe('failure');
    expect(conclusionTone('neutral')).toBe('neutral');
    expect(conclusionTone(undefined)).toBe('neutral');
  });

  it('links a commit only when it knows the repository', () => {
    expect(details({ commit: 'abcdef0123456789' })).toEqual([
      expect.objectContaining({ label: 'abcdef0', href: undefined }),
    ]);
    expect(details({ checks: '1' })[0]?.label).toBe('1 check');
  });
});
