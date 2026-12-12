/**
 * @vitest-environment jsdom
 */

import type { PreviousApp } from '@queries/connectors';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  previousAppRows,
  previousAppsActionable,
  setUpInEmail,
} from './previous-apps';
import { PreviousAppsCard } from './previous-apps-card';

const mocks = vi.hoisted(() => ({
  apps: [] as PreviousApp[],
  links: [] as { provider: string }[],
  catalog: new Map<string, { iconUrl?: string }>(),
  connect: vi.fn(),
  forget: vi.fn(),
  confirm: vi.fn(),
  icons: [] as (string | null | undefined)[],
}));

vi.mock('@queries/connectors', () => ({
  appConnectorKey: (slug: string) => `app/${slug}`,
  usePreviousApps: () => ({ isSuccess: true, data: mocks.apps }),
  useConnectorCatalogAppsQuery: () => ({
    isSuccess: true,
    data: mocks.catalog,
  }),
  useForgetPreviousAppsMutation: () => ({
    mutate: mocks.forget,
    isPending: false,
  }),
}));
vi.mock('@queries/email/link', () => ({
  useEmailLinksQuery: () => ({
    isSuccess: true,
    isError: false,
    data: { links: mocks.links },
  }),
}));
vi.mock('@core/connectors/connect-action', () => ({
  createConnectAction: (options: { key: () => string }) => ({
    connect: async () => mocks.connect(options.key()),
    busy: () => false,
  }),
}));
vi.mock('@core/connectors/ConnectorIcon', () => ({
  ConnectorIcon: (props: { iconUrl?: string | null }) => {
    mocks.icons.push(props.iconUrl);
    return null;
  },
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: vi.fn() },
}));
vi.mock('@ui', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@ui')>()),
  confirmDialog: mocks.confirm,
}));

const APPS: PreviousApp[] = [
  { slug: 'github', name: 'GitHub', connectable: true },
  { slug: 'gmail', name: 'Gmail', connectable: false },
  {
    slug: 'google',
    name: 'Google',
    connectable: true,
    iconUrl: 'https://server/google.png',
  },
  { slug: 'google_calendar', name: 'Google Calendar', connectable: false },
  { slug: 'slack', name: 'Slack', connectable: true },
  { slug: 'zoho_crm', name: 'Zoho CRM', connectable: false },
];

beforeEach(() => {
  mocks.apps = APPS;
  mocks.links = [];
  mocks.catalog = new Map([
    ['google', { iconUrl: 'https://catalog/google.png' }],
  ]);
  mocks.icons = [];
  mocks.connect.mockReset();
  mocks.forget.mockReset();
  mocks.confirm.mockReset();
});
afterEach(cleanup);

const slugs = (apps: readonly PreviousApp[]) => apps.map((app) => app.slug);

describe('previousAppRows', () => {
  it('splits apps to reauthenticate, email to set up, and the rest', () => {
    const rows = previousAppRows(APPS, new Set());
    expect(slugs(rows.reauth)).toEqual(['github', 'google', 'slack']);
    expect(slugs(rows.email)).toEqual(['gmail', 'google_calendar']);
    expect(slugs(rows.unavailable)).toEqual(['zoho_crm']);
    expect(previousAppsActionable(rows)).toBe(true);
  });

  it('leaves out email apps whose mail already syncs in Macro', () => {
    const rows = previousAppRows(
      [
        ...APPS,
        { slug: 'microsoft_outlook', name: 'Outlook', connectable: false },
      ],
      new Set(['GMAIL'])
    );
    expect(slugs(rows.email)).toEqual(['microsoft_outlook']);
  });

  it('has nothing to do once every app is connected again', () => {
    const rows = previousAppRows(
      APPS.filter((app) => app.slug === 'zoho_crm'),
      new Set()
    );
    expect(previousAppsActionable(rows)).toBe(false);
    expect(setUpInEmail('google_calendar')).toBe(true);
  });
});

describe('PreviousAppsCard', () => {
  it('disappears once nothing is left to reauthenticate or set up', () => {
    mocks.apps = APPS.filter((app) => !app.connectable);
    mocks.links = [{ provider: 'GMAIL' }];
    render(() => <PreviousAppsCard onOpenEmailSettings={vi.fn()} />);
    expect(screen.queryByRole('region')).toBeNull();
  });

  it('counts the apps to reauthenticate, collapsed with no dismiss', () => {
    render(() => <PreviousAppsCard onOpenEmailSettings={vi.fn()} />);

    const toggle = screen.getByRole('button', {
      name: 'You need to reauthenticate 3 apps',
    });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByRole('listitem')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Dismiss' })).toBeNull();
  });

  it('lists each app with its one action when expanded', async () => {
    const openEmail = vi.fn();
    render(() => <PreviousAppsCard onOpenEmailSettings={openEmail} />);
    fireEvent.click(
      screen.getByRole('button', { name: /reauthenticate 3 apps/ })
    );

    expect(
      screen.getAllByRole('listitem').map((item) => item.textContent)
    ).toEqual([
      'GitHubReauthenticate',
      'GoogleReauthenticate',
      'SlackReauthenticate',
      'Gmail and Google CalendarOpen Settings → Email',
      'Zoho CRMNo longer available in Macro',
    ]);
    // The catalog's icon wins over the server's.
    expect(mocks.icons).toContain('https://catalog/google.png');

    fireEvent.click(
      screen.getByRole('button', { name: 'Reauthenticate Slack' })
    );
    await Promise.resolve();
    expect(mocks.connect).toHaveBeenCalledWith('app/slack');

    fireEvent.click(
      screen.getByRole('button', { name: 'Open Settings → Email' })
    );
    expect(openEmail).toHaveBeenCalled();
  });

  it('forgets the apps only once the dismissal is confirmed', async () => {
    render(() => <PreviousAppsCard onOpenEmailSettings={vi.fn()} />);
    fireEvent.click(screen.getByRole('button', { name: /reauthenticate/ }));

    mocks.confirm.mockResolvedValueOnce(false);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    await vi.waitFor(() => expect(mocks.confirm).toHaveBeenCalledTimes(1));
    expect(mocks.forget).not.toHaveBeenCalled();

    mocks.confirm.mockResolvedValueOnce(true);
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    await vi.waitFor(() => expect(mocks.forget).toHaveBeenCalledTimes(1));
  });
});
