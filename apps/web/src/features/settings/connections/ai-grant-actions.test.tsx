import {
  githubPullRequestOpenTarget,
  setGithubPullRequestOpenTarget,
} from '@app/preferences/github-pull-request-open';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { AiGrantActions } from './ai-grant-actions';
import { GithubPullRequestOpenSetting } from './ai-provider';

const noop = () => {};

function actions(reconnectable?: boolean) {
  render(() => (
    <AiGrantActions
      status="action-required"
      held
      reconnectable={reconnectable}
      onConnect={noop}
      onReconnect={noop}
      onEnable={noop}
      onDisable={noop}
      onDisconnect={noop}
    />
  ));
}

afterEach(() => {
  cleanup();
  setGithubPullRequestOpenTarget('macro');
  localStorage.clear();
});

describe('a held connection that needs reconnecting', () => {
  it('offers Reconnect where connecting again goes somewhere', () => {
    actions();
    expect(screen.getByRole('button', { name: 'Reconnect' })).toBeTruthy();
  });

  it('offers no Reconnect where no source can connect the app', () => {
    actions(false);
    expect(screen.queryByRole('button', { name: 'Reconnect' })).toBeNull();
  });
});

describe('GithubPullRequestOpenSetting', () => {
  it('defaults to Open in Macro and switches to Open on GitHub', async () => {
    render(() => <GithubPullRequestOpenSetting />);

    const trigger = screen.getByRole('button', {
      name: /When clicking a GitHub pull request/,
    });
    expect(trigger.textContent).toContain('Open in Macro');
    expect(githubPullRequestOpenTarget()).toBe('macro');

    fireEvent.keyDown(trigger, { key: 'ArrowDown' });
    const githubOption = await screen.findByRole('option', {
      name: 'Open on GitHub',
    });
    fireEvent.pointerDown(githubOption);
    fireEvent.click(githubOption);

    expect(githubPullRequestOpenTarget()).toBe('github');
    expect(trigger.textContent).toContain('Open on GitHub');

    fireEvent.keyDown(trigger, { key: 'ArrowDown' });
    const macroOption = await screen.findByRole('option', {
      name: 'Open in Macro',
    });
    fireEvent.pointerDown(macroOption);
    fireEvent.click(macroOption);

    expect(githubPullRequestOpenTarget()).toBe('macro');
    expect(trigger.textContent).toContain('Open in Macro');
  });
});
