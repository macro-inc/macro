/** @vitest-environment jsdom */
import { cleanup, render, screen } from '@solidjs/testing-library';
import { err } from 'neverthrow';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GithubConnectPage } from './github-connect-page';

const mocks = vi.hoisted(() => ({
  status: vi.fn(),
  link: vi.fn(),
  navigate: vi.fn(),
  complete: vi.fn(),
  desktop: false,
  /** The link status the page's query reads, once set. */
  queried: undefined as
    | undefined
    | {
        read: () => string | undefined;
        write: (status: string | undefined) => void;
      },
}));

vi.mock('@queries/auth/github-link', () => ({
  readGithubLinkStatus: mocks.status,
  useGithubLinkStatusQuery: () => {
    const [status, setStatus] = createSignal<string>();
    mocks.queried = { read: status, write: setStatus };
    return {
      get isSuccess() {
        return status() !== undefined;
      },
      get data() {
        return { status: status() };
      },
    };
  },
}));
vi.mock('@queries/client', () => ({ queryClient: {} }));
vi.mock('@service-cognition/client', () => ({
  cognitionApiServiceClient: { completeConnectorConnect: mocks.complete },
}));
vi.mock('@core/auth/authorize-github', () => ({
  linkGithubAccount: mocks.link,
}));
vi.mock('@core/util/platform', () => ({
  isDesktopPlatform: () => mocks.desktop,
}));
vi.mock('@core/mobile/isNativeMobilePlatform', () => ({
  isNativeMobilePlatform: () => false,
}));
vi.mock('@solidjs/router', () => ({ useNavigate: () => mocks.navigate }));

beforeEach(() => {
  vi.clearAllMocks();
  mocks.desktop = false;
  sessionStorage.clear();
  mocks.link.mockResolvedValue(false);
  mocks.complete.mockResolvedValue(
    err([{ code: 'NOT_FOUND', message: 'Resource not found' }])
  );
});
afterEach(cleanup);

describe('the GitHub connect page', () => {
  it('starts the account link when the account is not linked', async () => {
    mocks.status.mockResolvedValue('unlinked');
    render(() => <GithubConnectPage />);
    await vi.waitFor(() => expect(mocks.link).toHaveBeenCalledOnce());
    expect(mocks.navigate).not.toHaveBeenCalled();
  });

  it('relinks an account whose token stopped working', async () => {
    mocks.status.mockResolvedValue('reauthentication_required');
    render(() => <GithubConnectPage />);
    await vi.waitFor(() => expect(mocks.link).toHaveBeenCalledOnce());
  });

  it('returns to Integrations once the account is linked', async () => {
    mocks.status.mockResolvedValue('linked');
    render(() => <GithubConnectPage />);
    await vi.waitFor(() =>
      expect(mocks.navigate).toHaveBeenCalledWith('/settings/connections', {
        replace: true,
      })
    );
    expect(mocks.link).not.toHaveBeenCalled();
    // The tab that opened this page hears of the link through the server.
    expect(mocks.complete).toHaveBeenCalledExactlyOnceWith({
      key: 'app/github',
    });
  });

  it('reports a link it just made to the server once', async () => {
    mocks.status.mockResolvedValue('unlinked');
    mocks.link.mockResolvedValue(true);
    render(() => <GithubConnectPage />);
    await vi.waitFor(() => expect(mocks.navigate).toHaveBeenCalledOnce());
    expect(mocks.complete).toHaveBeenCalledExactlyOnceWith({
      key: 'app/github',
    });
  });

  it('reports a link finished in the system browser once', async () => {
    mocks.desktop = true;
    mocks.status.mockResolvedValue('unlinked');
    render(() => <GithubConnectPage />);
    await screen.findByText('Finish connecting GitHub in your browser.');
    expect(mocks.complete).not.toHaveBeenCalled();

    mocks.queried?.write('linked');
    await vi.waitFor(() => expect(mocks.navigate).toHaveBeenCalled());
    mocks.queried?.write('reauthentication_required');
    mocks.queried?.write('linked');
    expect(mocks.complete).toHaveBeenCalledExactlyOnceWith({
      key: 'app/github',
    });
  });

  it('offers a retry, never a loop, after GitHub returns without a link', async () => {
    mocks.status.mockResolvedValue('unlinked');
    sessionStorage.setItem('github-connect-started', '1');
    render(() => <GithubConnectPage />);
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
    expect(mocks.link).not.toHaveBeenCalled();
    expect(mocks.complete).not.toHaveBeenCalled();
  });

  it('waits for the system browser in the desktop app', async () => {
    mocks.desktop = true;
    mocks.status.mockResolvedValue('unlinked');
    render(() => <GithubConnectPage />);
    expect(
      await screen.findByText('Finish connecting GitHub in your browser.')
    ).toBeTruthy();
  });
});
