import { pullRequestDestination } from '@app/features/block-pr/hooks/usePullRequestOpener';
import type { ForeignEntity } from '@service-storage/generated/schemas';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  githubExternalUrl,
  githubPullRequestOpenTarget,
  openGithubPullRequestsOnGithub,
  parseGithubPullRequestOpenTarget,
  setGithubPullRequestOpenTarget,
  tryOpenGithubPullRequestExternally,
} from './github-pull-request-open';
import { usePreference } from './use-preference';

afterEach(() => {
  setGithubPullRequestOpenTarget('macro');
  localStorage.clear();
});

describe('usePreference', () => {
  it('follows a change another tab on another page writes', () => {
    createRoot((dispose) => {
      const [value] = usePreference('macro:pref:test:sync-tabs', {
        default: true,
        syncTabs: true,
      });
      expect(value()).toBe(true);

      localStorage.setItem('macro:pref:test:sync-tabs', 'false');
      window.dispatchEvent(
        new StorageEvent('storage', {
          key: 'macro:pref:test:sync-tabs',
          newValue: 'false',
          storageArea: localStorage,
          url: 'https://dev.macro.com/app/settings',
        })
      );
      expect(value()).toBe(false);
      dispose();
    });
  });
});

describe('githubPullRequestOpenTarget preference and routing', () => {
  it('defaults to macro, persists changes, and normalizes invalid values', () => {
    expect(githubPullRequestOpenTarget()).toBe('macro');
    expect(openGithubPullRequestsOnGithub()).toBe(false);

    setGithubPullRequestOpenTarget('github');
    expect(githubPullRequestOpenTarget()).toBe('github');
    expect(openGithubPullRequestsOnGithub()).toBe(true);
    expect(
      localStorage.getItem('macro:pref:github:pull-request-open-target')
    ).toBe('"github"');

    expect(parseGithubPullRequestOpenTarget('github')).toBe('github');
    expect(parseGithubPullRequestOpenTarget('macro')).toBe('macro');
    expect(parseGithubPullRequestOpenTarget('invalid')).toBe('macro');
    expect(parseGithubPullRequestOpenTarget(null)).toBe('macro');
  });

  it('follows cross-tab storage updates', () => {
    localStorage.setItem(
      'macro:pref:github:pull-request-open-target',
      '"github"'
    );
    window.dispatchEvent(
      new StorageEvent('storage', {
        key: 'macro:pref:github:pull-request-open-target',
        newValue: '"github"',
        storageArea: localStorage,
        url: 'https://dev.macro.com/app/settings',
      })
    );
    expect(githubPullRequestOpenTarget()).toBe('github');
  });

  it('validates https github.com URLs and rejects unsafe or non-GitHub URLs', () => {
    expect(
      githubExternalUrl('https://github.com/macro-inc/macro/pull/42')
    ).toBe('https://github.com/macro-inc/macro/pull/42');
    expect(
      githubExternalUrl(' https://www.github.com/org/repo/pull/7#issuecomment ')
    ).toBe('https://www.github.com/org/repo/pull/7#issuecomment');
    expect(githubExternalUrl('https://github.com/org/\trepo\n/pull/7')).toBe(
      'https://github.com/org/repo/pull/7'
    );

    expect(
      githubExternalUrl('http://github.com/org/repo/pull/1')
    ).toBeUndefined();
    expect(
      githubExternalUrl('https://github.com:8443/org/repo/pull/1')
    ).toBeUndefined();
    expect(
      githubExternalUrl('https://evil.com/org/repo/pull/1')
    ).toBeUndefined();
    expect(
      githubExternalUrl('https://github.com.evil.com/org/repo/pull/1')
    ).toBeUndefined();
    expect(
      githubExternalUrl(
        ['https://', 'user', '@github.com/org/repo/pull/1'].join('')
      )
    ).toBeUndefined();
    expect(githubExternalUrl('https://github.com/')).toBeUndefined();
    expect(githubExternalUrl('javascript:alert(1)')).toBeUndefined();
    expect(githubExternalUrl('')).toBeUndefined();
    expect(githubExternalUrl(undefined)).toBeUndefined();
  });

  it('routes to GitHub only when preferred and a valid GitHub URL exists', () => {
    const openUrl = vi.fn();
    const prUrl = 'https://github.com/macro-inc/macro/pull/99';

    expect(
      tryOpenGithubPullRequestExternally(prUrl, {
        openTarget: 'macro',
        openUrl,
      })
    ).toBe(false);
    expect(openUrl).not.toHaveBeenCalled();

    expect(
      tryOpenGithubPullRequestExternally(prUrl, {
        openTarget: 'github',
        openUrl,
      })
    ).toBe(true);
    expect(openUrl).toHaveBeenCalledWith(prUrl);

    openUrl.mockClear();
    expect(
      tryOpenGithubPullRequestExternally(undefined, {
        openTarget: 'github',
        openUrl,
      })
    ).toBe(false);
    expect(
      tryOpenGithubPullRequestExternally('https://example.com/pull/99', {
        openTarget: 'github',
        openUrl,
      })
    ).toBe(false);
    expect(openUrl).not.toHaveBeenCalled();
  });

  it('resolves pullRequestDestination in both modes and falls back when URL is absent', () => {
    const syncedPr: ForeignEntity = {
      id: 'pr-1',
      foreignEntityId: 'macro-inc/macro/pull/42',
      foreignEntitySource: 'github_pull_request',
      metadata: { url: 'https://github.com/macro-inc/macro/pull/42' },
      createdAt: '',
      updatedAt: '',
      storedForAuthEntity: '',
      storedForId: '',
    };

    expect(pullRequestDestination({ id: 'pr-1' }, syncedPr, 'macro')).toEqual({
      kind: 'app',
      id: 'pr-1',
    });

    expect(pullRequestDestination({ id: 'pr-1' }, syncedPr, 'github')).toEqual({
      kind: 'github',
      url: 'https://github.com/macro-inc/macro/pull/42',
    });

    expect(
      pullRequestDestination(
        { id: 'pr-1', url: 'https://github.com/macro-inc/macro/pull/42' },
        undefined,
        'github'
      )
    ).toEqual({
      kind: 'github',
      url: 'https://github.com/macro-inc/macro/pull/42',
    });

    // Without a GitHub URL on target or entity, falls back cleanly to Macro's native PR view.
    expect(pullRequestDestination({ id: 'pr-1' }, undefined, 'github')).toEqual(
      { kind: 'app', id: 'pr-1' }
    );
  });
});
