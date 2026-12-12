/**
 * @vitest-environment jsdom
 */

import type { PreviousApp } from '@queries/connectors';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { previousAppGroups, setUpInEmail } from './previous-apps';
import { PreviousAppsCard } from './previous-apps-card';

const mocks = vi.hoisted(() => ({
  apps: [] as PreviousApp[],
  connect: vi.fn(),
  forget: vi.fn(),
  confirm: vi.fn(),
}));

vi.mock('@queries/connectors', () => ({
  appConnectorKey: (slug: string) => `app/${slug}`,
  usePreviousApps: () => ({ isSuccess: true, data: mocks.apps }),
  useForgetPreviousAppsMutation: () => ({
    mutate: mocks.forget,
    isPending: false,
  }),
}));
vi.mock('@core/connectors/connect-action', () => ({
  createConnectAction: (options: { key: () => string }) => ({
    connect: async () => mocks.connect(options.key()),
    busy: () => false,
  }),
}));
vi.mock('@core/connectors/ConnectorIcon', () => ({
  ConnectorIcon: () => null,
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: vi.fn() },
}));
vi.mock('@ui', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@ui')>()),
  confirmDialog: mocks.confirm,
}));

const APPS: PreviousApp[] = [
  { slug: 'gmail', name: 'Gmail', connectable: false },
  { slug: 'google', name: 'Google', connectable: true },
  { slug: 'linear', name: 'Linear', connectable: true },
  { slug: 'zoho', name: 'Zoho', connectable: false },
];

beforeEach(() => {
  mocks.apps = APPS;
  mocks.connect.mockReset();
  mocks.forget.mockReset();
  mocks.confirm.mockReset();
});
afterEach(cleanup);

describe('previous apps', () => {
  it('lists the apps to reconnect before those Macro no longer offers', () => {
    const groups = previousAppGroups(APPS);
    expect(groups.reconnect.map((app) => app.slug)).toEqual([
      'google',
      'linear',
    ]);
    expect(groups.unavailable.map((app) => app.slug)).toEqual([
      'gmail',
      'zoho',
    ]);
  });

  it('sends email and calendar apps to Settings → Email', () => {
    expect(setUpInEmail('gmail')).toBe(true);
    expect(setUpInEmail('google_calendar')).toBe(true);
    expect(setUpInEmail('zoho')).toBe(false);
  });
});

describe('PreviousAppsCard', () => {
  it('shows nothing when there is nothing from a previous setup', () => {
    mocks.apps = [];
    render(() => <PreviousAppsCard onOpenEmailSettings={vi.fn()} />);
    expect(screen.queryByRole('region')).toBeNull();
  });

  it('starts collapsed, and lists each app with what can be done', async () => {
    const openEmail = vi.fn();
    render(() => <PreviousAppsCard onOpenEmailSettings={openEmail} />);

    const toggle = screen.getByRole('button', {
      name: /Reconnect apps from your previous setup/,
    });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(toggle.textContent).toContain('2 to reconnect');
    expect(screen.queryByText('Linear')).toBeNull();

    fireEvent.click(toggle);

    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    const items = screen
      .getAllByRole('listitem')
      .map((item) => item.textContent);
    expect(items).toEqual([
      'GoogleReconnect',
      'LinearReconnect',
      'GmailSet up in Settings → Email',
      'ZohoNo longer available in Macro',
    ]);

    fireEvent.click(screen.getByRole('button', { name: 'Reconnect Linear' }));
    await Promise.resolve();
    expect(mocks.connect).toHaveBeenCalledWith('app/linear');

    fireEvent.click(
      screen.getByRole('button', { name: 'Set up in Settings → Email' })
    );
    expect(openEmail).toHaveBeenCalled();
  });

  it('says when nothing is left to reconnect', () => {
    mocks.apps = APPS.filter((app) => !app.connectable);
    render(() => <PreviousAppsCard onOpenEmailSettings={vi.fn()} />);
    expect(
      screen.getByRole('button', { name: /previous setup/ }).textContent
    ).toContain('Nothing left to reconnect');
  });

  it('forgets the apps only once the dismissal is confirmed', async () => {
    render(() => <PreviousAppsCard onOpenEmailSettings={vi.fn()} />);

    mocks.confirm.mockResolvedValueOnce(false);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    await vi.waitFor(() => expect(mocks.confirm).toHaveBeenCalledTimes(1));
    expect(mocks.forget).not.toHaveBeenCalled();

    mocks.confirm.mockResolvedValueOnce(true);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    await vi.waitFor(() => expect(mocks.forget).toHaveBeenCalledTimes(1));
  });
});
