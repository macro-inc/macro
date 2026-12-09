/**
 * @vitest-environment jsdom
 *
 * The header's pull request metadata is a button when the host opens pull
 * requests in Macro, as other Macro items are, and a GitHub link otherwise.
 */

import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ChangesHeader } from './ChangesHeader';

const url = 'https://github.com/acme/app/pull/42';

function renderHeader(pullRequestOpensInApp: boolean) {
  const onViewPullRequest = vi.fn<(event: MouseEvent) => void>();
  render(() => (
    <ChangesHeader
      spotlit={false}
      range="feature → main"
      pullRequestUrl={url}
      pullRequestOpensInApp={pullRequestOpensInApp}
      onViewPullRequest={onViewPullRequest}
      onClose={() => {}}
    />
  ));
  return onViewPullRequest;
}

afterEach(cleanup);

describe('the Changes header pull request', () => {
  it('is a button that opens through the host when it opens in Macro', () => {
    const onViewPullRequest = renderHeader(true);
    const view = screen.getByRole('button', { name: 'View pull request #42' });
    expect(view.getAttribute('href')).toBeNull();
    expect(screen.queryByRole('link')).toBeNull();

    fireEvent.click(view, { shiftKey: true });

    expect(onViewPullRequest).toHaveBeenCalledOnce();
    expect(onViewPullRequest.mock.calls[0]?.[0].shiftKey).toBe(true);
  });

  it('is a GitHub link, still opened through the host, otherwise', () => {
    const onViewPullRequest = renderHeader(false);
    const link = screen.getByRole('link', { name: 'View pull request #42' });
    expect(link.getAttribute('href')).toBe(url);

    fireEvent.click(link);
    expect(onViewPullRequest).toHaveBeenCalledOnce();

    // A middle click is the browser's.
    fireEvent.click(link, { button: 1 });
    expect(onViewPullRequest).toHaveBeenCalledOnce();
  });
});
