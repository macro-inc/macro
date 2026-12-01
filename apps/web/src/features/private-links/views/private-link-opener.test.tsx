import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  PrivateLinkOpenerSources,
  PrivateLinkResolution,
} from '../context/contracts';
import { PrivateLinkOpener } from './private-link-opener';

afterEach(cleanup);

const ITEM_TITLE = 'Q3 acquisition plan';

/** A fake app: sign-in state and the server's answer are signals the test sets. */
function setup(
  options: {
    authenticated?: boolean | undefined;
    resolution?: PrivateLinkResolution;
    openable?: boolean;
  } = {}
) {
  const [authenticated, setAuthenticated] = createSignal(
    'authenticated' in options ? options.authenticated : true
  );
  const [resolution, setResolution] = createSignal<PrivateLinkResolution>(
    options.resolution ?? { status: 'pending' }
  );
  const open = vi.fn((_path: string) => options.openable ?? true);
  const signIn = vi.fn();
  const retry = vi.fn();
  const resolutionReads = vi.fn();
  const sources: PrivateLinkOpenerSources = {
    authenticated,
    email: () => 'viewer@example.com',
    resolution: () => {
      resolutionReads();
      return resolution();
    },
    retry,
    open,
    signIn,
  };
  render(() => <PrivateLinkOpener sources={sources} />);
  return {
    open,
    signIn,
    retry,
    resolutionReads,
    setAuthenticated,
    setResolution,
  };
}

describe('PrivateLinkOpener', () => {
  it('opens the path the link resolves to', () => {
    const app = setup();
    expect(screen.getByText('Opening link…')).toBeTruthy();
    expect(app.open).not.toHaveBeenCalled();

    app.setResolution({ status: 'resolved', path: '/md/doc-1' });

    expect(app.open).toHaveBeenCalledExactlyOnceWith('/md/doc-1');
    expect(screen.queryByText("You don't have access to this link")).toBeNull();
  });

  it('shows no access, and nothing about the item, when the link is not found', () => {
    setup({ resolution: { status: 'not-found' } });

    expect(screen.getByText("You don't have access to this link")).toBeTruthy();
    expect(
      screen.getByText(
        'Ask the person who shared it to give you access in Macro.'
      )
    ).toBeTruthy();
    expect(screen.getByText('Signed in as viewer@example.com')).toBeTruthy();
    expect(document.body.textContent).not.toContain(ITEM_TITLE);
    expect(document.body.textContent).not.toContain('doc-1');
  });

  it('shows no access for a path the app will not open', () => {
    const app = setup({
      resolution: { status: 'resolved', path: '/settings/account' },
      openable: false,
    });

    expect(app.open).toHaveBeenCalledExactlyOnceWith('/settings/account');
    expect(screen.getByText("You don't have access to this link")).toBeTruthy();
  });

  it('asks a signed-out visitor to sign in without resolving the link', () => {
    const app = setup({ authenticated: false });

    expect(screen.getByText('Sign in to open this link')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
    expect(app.signIn).toHaveBeenCalledOnce();
    expect(app.resolutionReads).not.toHaveBeenCalled();
    expect(app.open).not.toHaveBeenCalled();
  });

  it('waits for sign-in to be confirmed before resolving', () => {
    const app = setup({
      authenticated: undefined,
      resolution: { status: 'resolved', path: '/md/doc-1' },
    });
    expect(app.open).not.toHaveBeenCalled();

    app.setAuthenticated(true);

    expect(app.open).toHaveBeenCalledExactlyOnceWith('/md/doc-1');
  });

  it('offers a retry when resolving fails for another reason', () => {
    const app = setup({ resolution: { status: 'failed' } });

    expect(screen.getByText("Couldn't open this link")).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(app.retry).toHaveBeenCalledOnce();
  });
});
