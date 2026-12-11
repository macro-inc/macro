import { queryClient } from '@queries/client';
import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AccountManagerCard } from './account-manager-card';
import { EditScopesDialog } from './edit-scopes-dialog';

const MANAGED = 'macro|person@example.com';
const MANAGER = 'macro|agent@example.com';
const PLACEHOLDER_MANAGER = 'macro|ops-helper@agents.macro.invalid';
const GRANT_ID = '019a4f2e-7c1b-7d3a-9e2f-3b1c8d5a6f70';

const mocks = vi.hoisted(() => ({
  viewer: '',
  getGrant: vi.fn(),
  respond: vi.fn(),
  claim: vi.fn(),
  revoke: vi.fn(),
  setScopes: vi.fn(),
  renew: vi.fn(),
}));

vi.mock('@core/context/user', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useUserId: () => () => mocks.viewer,
}));

vi.mock('@service-storage/client', () => ({
  storageServiceClient: {
    getAccountManagerGrant: mocks.getGrant,
    respondToAccountManagerRequest: mocks.respond,
    claimAccountManagerToken: mocks.claim,
    revokeAccountManagerGrant: mocks.revoke,
    setAccountManagerScopes: mocks.setScopes,
    renewAccountManagerGrant: mocks.renew,
  },
}));

function grant(status: string, requestedBy: 'managed' | 'manager') {
  return {
    id: GRANT_ID,
    managedUserId: MANAGED,
    managerUserId: MANAGER,
    requestedBy,
    status,
    expiresAt: status === 'approved' ? '2026-11-11T00:00:00Z' : null,
    createdAt: '2026-11-04T00:00:00Z',
    claimedAt: null,
    lastUsedAt: null,
    scopes: ['mail_read', 'calendar'],
    managerProfile: {
      teamId: '019a4f2e-7c1b-7d3a-9e2f-3b1c8d5a6f71',
      teamName: 'Acme Ops',
      createdByUserId: 'macro|creator@example.com',
    },
  };
}

const ACTIVE_GRANT: AccountManagerGrant = {
  ...grant('active', 'manager'),
  status: 'active',
  scopes: ['mail_read', 'calendar'],
};

function lastButton(name: string) {
  const buttons = screen.getAllByRole('button', { name });
  const last = buttons[buttons.length - 1];
  if (!last) throw new Error(`expected a ${name} button`);
  return last;
}

/** Access the manager claimed: active until a date, or lapsed. */
function access(status: 'active' | 'expired') {
  return {
    ...grant(status, 'manager'),
    expiresAt: '2027-01-09T12:00:00Z',
    idleExpiresAt: status === 'active' ? '2026-12-17T12:00:00Z' : null,
    claimedAt: '2026-12-10T00:00:00Z',
  };
}

async function showCard(
  viewer: string,
  shown: ReturnType<typeof grant> | ReturnType<typeof access>
) {
  mocks.viewer = viewer;
  mocks.getGrant.mockResolvedValue(ok(shown));
  render(() => (
    <QueryClientProvider client={queryClient}>
      <AccountManagerCard grantId={GRANT_ID} />
    </QueryClientProvider>
  ));
  await waitFor(() => expect(mocks.getGrant).toHaveBeenCalled());
}

describe('AccountManagerCard', () => {
  beforeEach(() => {
    queryClient.clear();
    vi.clearAllMocks();
  });
  afterEach(cleanup);

  it('approving takes a confirmation before anything is granted', async () => {
    await showCard(MANAGED, grant('pending', 'manager'));
    mocks.respond.mockResolvedValue(ok(grant('approved', 'manager')));

    fireEvent.click(await screen.findByRole('button', { name: 'Approve' }));
    expect(mocks.respond).not.toHaveBeenCalled();

    const buttons = await screen.findAllByRole('button', { name: 'Approve' });
    const confirm = buttons[buttons.length - 1];
    if (!confirm) throw new Error('expected the confirm button');
    fireEvent.click(confirm);

    await waitFor(() =>
      expect(mocks.respond).toHaveBeenCalledWith({
        id: GRANT_ID,
        decision: 'approve',
        scopes: ['mail_read', 'calendar'],
      })
    );
  });

  it('the person approves only the scopes left checked', async () => {
    await showCard(MANAGED, grant('pending', 'manager'));
    mocks.respond.mockResolvedValue(ok(grant('approved', 'manager')));

    fireEvent.click(await screen.findByRole('button', { name: 'Approve' }));
    const calendar = await screen.findByRole('checkbox', { name: /Calendar/ });
    expect(calendar).toHaveProperty('checked', true);
    expect(screen.getByRole('checkbox', { name: /Send mail/ })).toHaveProperty(
      'checked',
      false
    );

    fireEvent.click(calendar);
    fireEvent.click(screen.getByRole('checkbox', { name: /Tasks/ }));
    fireEvent.click(lastButton('Approve'));

    await waitFor(() =>
      expect(mocks.respond).toHaveBeenCalledWith({
        id: GRANT_ID,
        decision: 'approve',
        scopes: ['mail_read', 'tasks'],
      })
    );
  });

  it('approving needs at least one scope', async () => {
    await showCard(MANAGED, grant('pending', 'manager'));

    fireEvent.click(await screen.findByRole('button', { name: 'Approve' }));
    fireEvent.click(await screen.findByRole('checkbox', { name: /Read mail/ }));
    fireEvent.click(screen.getByRole('checkbox', { name: /Calendar/ }));

    expect(lastButton('Approve')).toHaveProperty('disabled', true);
  });

  it('a manager approving a person’s request sends no scopes of its own', async () => {
    await showCard(MANAGER, grant('pending', 'managed'));
    mocks.respond.mockResolvedValue(ok(grant('approved', 'managed')));

    fireEvent.click(await screen.findByRole('button', { name: 'Approve' }));
    expect(
      await screen.findByRole('checkbox', { name: /Calendar/ })
    ).toHaveProperty('disabled', true);
    fireEvent.click(lastButton('Approve'));

    await waitFor(() =>
      expect(mocks.respond).toHaveBeenCalledWith({
        id: GRANT_ID,
        decision: 'approve',
      })
    );
  });

  it('shows the person who the agent is, on the card and when confirming', async () => {
    await showCard(MANAGED, grant('pending', 'manager'));

    const line = await screen.findByText(
      /^agent@example\.com · Agent teammate on Acme Ops · Created by /
    );
    expect(line).toBeTruthy();

    fireEvent.click(await screen.findByRole('button', { name: 'Approve' }));

    await screen.findByText('Acme Ops');
    expect(screen.getByText('Address')).toBeTruthy();
    expect(screen.getByText('agent@example.com')).toBeTruthy();
    expect(screen.getAllByText('Created by').length).toBe(1);
  });

  it('never shows an agent teammate’s placeholder address', async () => {
    await showCard(MANAGED, {
      ...grant('pending', 'manager'),
      managerUserId: PLACEHOLDER_MANAGER,
    });

    await screen.findByText(/^Agent teammate on Acme Ops · Created by /);

    expect(screen.queryByText(/agents\.macro\.invalid/)).toBeNull();
  });

  it('does not describe the agent to the agent itself', async () => {
    await showCard(MANAGER, grant('pending', 'managed'));

    await screen.findByRole('button', { name: 'Approve' });

    expect(screen.queryByText(/Agent teammate on/)).toBeNull();
  });

  it('the side that asked can withdraw but not approve', async () => {
    await showCard(MANAGED, grant('pending', 'managed'));

    await screen.findByRole('button', { name: 'Withdraw' });

    expect(screen.queryByRole('button', { name: 'Approve' })).toBeNull();
  });

  it('only the manager is offered the token', async () => {
    await showCard(MANAGED, grant('approved', 'manager'));

    await screen.findByText(/^Expires .* unless the token is revealed$/);

    expect(screen.queryByRole('button', { name: 'Reveal token' })).toBeNull();
  });

  it('reveals the token once to the manager', async () => {
    await showCard(MANAGER, grant('approved', 'manager'));
    mocks.claim.mockResolvedValue(
      ok({ grant: grant('active', 'manager'), token: 'mak_secret' })
    );

    fireEvent.click(
      await screen.findByRole('button', { name: 'Reveal token' })
    );

    await screen.findByDisplayValue('mak_secret');
    expect(mocks.claim).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('button', { name: 'Reveal token' })).toBeNull();
  });

  it.each(['declined', 'revoked', 'expired'])(
    'offers no actions once %s',
    async (status) => {
      await showCard(MANAGER, grant(status, 'manager'));

      await screen.findByText(/declined|ended|expired/);

      expect(screen.queryAllByRole('button')).toEqual([]);
    }
  );

  it('shows the person when active access ends and lets them renew it', async () => {
    await showCard(MANAGED, access('active'));
    mocks.renew.mockResolvedValue(ok(access('active')));

    await screen.findByText(/^Access until Dec 17, 2026$/);
    fireEvent.click(await screen.findByRole('button', { name: 'Renew' }));

    await waitFor(() =>
      expect(mocks.renew).toHaveBeenCalledWith({ id: GRANT_ID })
    );
  });

  it('the manager sees when its access ends but cannot renew it', async () => {
    await showCard(MANAGER, access('active'));

    await screen.findByText(/^Access until/);

    expect(screen.queryByRole('button', { name: 'Renew' })).toBeNull();
  });

  it('offers the person a renewal once access lapses', async () => {
    await showCard(MANAGED, access('expired'));

    await screen.findByText(/access to your account expired$/);

    expect(screen.getByRole('button', { name: 'Renew' })).toBeTruthy();
  });

  it('tells the manager to ask for a renewal once access lapses', async () => {
    await showCard(MANAGER, access('expired'));

    await screen.findByText('Ask them to renew it');

    expect(screen.queryAllByRole('button')).toEqual([]);
  });

  it('shows the unavailable label for a status it does not know', async () => {
    await showCard(MANAGER, grant('suspended', 'manager'));

    await screen.findByText('This request isn’t available');
  });

  it('says so when the viewer may not see the request', async () => {
    mocks.viewer = MANAGER;
    mocks.getGrant.mockResolvedValue(err([{ code: 'NOT_FOUND' }]));
    render(() => (
      <QueryClientProvider client={queryClient}>
        <AccountManagerCard grantId={GRANT_ID} />
      </QueryClientProvider>
    ));

    await screen.findByText('This request isn’t available');
  });
});

describe('EditScopesDialog', () => {
  beforeEach(() => {
    queryClient.clear();
    vi.clearAllMocks();
  });
  afterEach(cleanup);

  it('saves the scopes the person picks and closes', async () => {
    const onClose = vi.fn();
    mocks.setScopes.mockResolvedValue(ok(grant('active', 'manager')));
    render(() => (
      <QueryClientProvider client={queryClient}>
        <EditScopesDialog
          grant={ACTIVE_GRANT}
          managerName="Agent"
          onClose={onClose}
        />
      </QueryClientProvider>
    ));

    fireEvent.click(await screen.findByRole('checkbox', { name: /Send mail/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));

    await waitFor(() =>
      expect(mocks.setScopes).toHaveBeenCalledWith({
        id: GRANT_ID,
        scopes: ['mail_read', 'mail_send', 'calendar'],
      })
    );
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it('stays open and says so when saving fails', async () => {
    const onClose = vi.fn();
    mocks.setScopes.mockResolvedValue(err([{ code: 'FORBIDDEN' }]));
    render(() => (
      <QueryClientProvider client={queryClient}>
        <EditScopesDialog
          grant={ACTIVE_GRANT}
          managerName="Agent"
          onClose={onClose}
        />
      </QueryClientProvider>
    ));

    fireEvent.click(await screen.findByRole('button', { name: 'Save' }));

    await screen.findByRole('alert');
    expect(onClose).not.toHaveBeenCalled();
  });
});
