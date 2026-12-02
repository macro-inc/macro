import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal, type JSX, onCleanup } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { CrmTeamRole } from '../core/team-config';
import { Crm } from './crm-settings';

const DEFAULT_STAGES = [
  { id: 'lead', label: 'Lead' },
  { id: 'demo', label: 'Demo' },
  { id: 'customer', label: 'Customer' },
];

const state = vi.hoisted(() => ({
  role: 'admin' as CrmTeamRole,
  crmEnabled: true,
  canAccess: (): boolean => true,
  accessState: undefined as
    | (() => 'pending' | 'allowed' | 'denied' | 'error')
    | undefined,
  retryAccess: vi.fn(async () => {}),
  customized: false,
  sourceMounted: vi.fn(),
  sourceDisposed: vi.fn(),
  privacyMounted: vi.fn(),
  privacyDisposed: vi.fn(),
  patch: vi.fn(),
  replace: vi.fn(),
  reset: vi.fn(),
  updateConfig: vi.fn(),
  setBlocked: vi.fn(),
  blocked: [] as string[],
  mailboxes: [] as {
    linkId: string;
    email: string;
    userId: string;
    sharing: boolean;
  }[],
  trash: [] as Record<string, unknown>[],
  removal: undefined as Record<string, unknown> | undefined,
  preview: vi.fn(),
  remove: vi.fn(),
  restore: vi.fn(),
  success: vi.fn(),
  failure: vi.fn(),
}));

function fakeQuery<T>(data: () => T | undefined) {
  return {
    get data() {
      return data();
    },
    get isSuccess() {
      return data() !== undefined;
    },
    get isPending() {
      return data() === undefined;
    },
    isLoading: false,
    isError: false,
    refetch: vi.fn(),
  };
}

vi.mock('./email-privacy', () => ({
  CrmEmailPrivacySettings: (props: {
    renderOverview: (content: JSX.Element) => JSX.Element;
  }) => {
    state.privacyMounted();
    onCleanup(state.privacyDisposed);
    return props.renderOverview(<div>Email contribution settings</div>);
  },
}));
vi.mock('../components/stage-icon', () => ({ CrmStageIcon: () => null }));
vi.mock('@core/component/UserIcon', () => ({ UserIcon: () => null }));
vi.mock('../context/crm-context', () => ({
  useCrmContext: () => ({
    canAccess: () => state.canAccess(),
    accessState: () =>
      state.accessState?.() ?? (state.canAccess() ? 'allowed' : 'denied'),
    retryAccess: state.retryAccess,
    feedback: { success: state.success, failure: state.failure },
    MemberAccess: () => <p>Who can use CRM</p>,
    isTeamAdmin: () => () => state.role !== 'member',
    userId: () => 'me',
    createMailboxRemoval: () => ({
      createSharedMailboxes: (enabled: () => boolean) =>
        fakeQuery(() => (enabled() ? state.mailboxes : undefined)),
      createTrash: () => fakeQuery(() => state.trash),
      createTrashRemoval: () => fakeQuery(() => state.removal),
      preview: state.preview,
      remove: state.remove,
      restore: state.restore,
    }),
  }),
}));
vi.mock('./use-crm', () => {
  const canEdit = () => state.role !== 'member';
  const trackSource = (name: string) => {
    state.sourceMounted(name);
    onCleanup(() => state.sourceDisposed(name));
  };
  return {
    useCurrentTeamQuery: () => ({
      data: {
        team: { id: 'team', crm_enabled: state.crmEnabled },
        members: [{ user_id: 'me', role: state.role }],
      },
    }),
    useIsTeamAdmin: () => canEdit,
    usePatchTeamCrmSettingsMutation: () => ({
      mutate: state.patch,
      isPending: false,
    }),
    useCrmPermissions: () => ({
      canEditStages: canEdit,
      permissions: () => ({
        editStages: 'admin',
        moveClosedDeals: 'admin',
        deleteRecords: 'admin',
      }),
    }),
    useTeamCrmConfig: () => {
      trackSource('team settings');
      return {
        config: () => ({ excludePersonalEmails: true }),
        isLoading: () => false,
        isError: () => false,
        update: { mutate: state.updateConfig, isPending: false },
      };
    },
    useBlockedDomains: () => {
      trackSource('blocked domains');
      return {
        domains: () => state.blocked,
        isPending: () => false,
        isError: () => false,
        setBlocked: { mutate: state.setBlocked, isPending: false },
      };
    },
    useQuickAccessCrmCompaniesQuery: () => ({
      companies: () => [],
      query: { isLoading: false },
    }),
    useDealStages: () => {
      trackSource('stages');
      return {
        stages: () => DEFAULT_STAGES,
        isCustomized: () => state.customized,
        isLoading: () => false,
        isError: () => false,
      };
    },
    useReplaceCrmStagesMutation: () => ({
      mutate: state.replace,
      isPending: false,
    }),
    useResetCrmStagesMutation: () => ({
      mutate: state.reset,
      isPending: false,
    }),
  };
});

beforeEach(() => {
  vi.stubGlobal('scrollTo', vi.fn());
  state.role = 'admin';
  state.crmEnabled = true;
  state.canAccess = () => true;
  state.accessState = undefined;
  state.retryAccess.mockClear();
  state.customized = false;
  state.sourceMounted.mockReset();
  state.sourceDisposed.mockReset();
  state.privacyMounted.mockReset();
  state.privacyDisposed.mockReset();
  state.patch.mockReset();
  state.replace.mockReset();
  state.reset.mockReset();
  state.updateConfig.mockReset();
  state.setBlocked.mockReset();
  state.blocked = [];
  state.mailboxes = [];
  state.trash = [];
  state.removal = undefined;
  state.preview.mockReset();
  state.remove.mockReset();
  state.restore.mockReset();
  state.success.mockReset();
  state.failure.mockReset();
});

afterEach(cleanup);

it('opens with who can use CRM, above email contribution', () => {
  render(() => <Crm />);

  const access = screen.getByText('Who can use CRM');
  const contribution = screen.getByText('Email contribution settings');
  expect(
    access.compareDocumentPosition(contribution) &
      Node.DOCUMENT_POSITION_FOLLOWING
  ).toBeTruthy();
});

it('does not construct protected settings sources for a denied member', () => {
  state.role = 'member';
  state.canAccess = () => false;
  render(() => <Crm />);

  expect(state.sourceMounted).not.toHaveBeenCalled();
  expect(state.privacyMounted).toHaveBeenCalledOnce();
  expect(screen.getByText('Email contribution settings')).toBeTruthy();
});

it.each(['pending', 'error'] as const)(
  'keeps stage and email sync settings while the access check is %s',
  (access) => {
    state.canAccess = () => false;
    state.accessState = () => access;
    render(() => <Crm />);

    expect(state.sourceMounted.mock.calls.map(([name]) => name)).toEqual(
      expect.arrayContaining(['stages', 'team settings', 'blocked domains'])
    );
    expect(screen.getByText('Demo')).toBeTruthy();
  }
);

it('reports a failed access check in a settings row with its retry', () => {
  state.canAccess = () => false;
  state.accessState = () => 'error';
  render(() => <Crm />);

  expect(screen.getByRole('alert').textContent).toBe(
    "Couldn't check your CRM access."
  );
  // The list views' full-pane empty state would push the settings off screen.
  expect(
    screen.queryByText('Please try again to reload this view.')
  ).toBeNull();
  fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
  expect(state.retryAccess).toHaveBeenCalledOnce();
});

it.each(['pending', 'allowed', 'denied'] as const)(
  'shows no access failure while the check is %s',
  (access) => {
    state.canAccess = () => access === 'allowed';
    state.accessState = () => access;
    render(() => <Crm />);

    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
  }
);

it('disposes protected settings sources on revocation and keeps contribution mounted', () => {
  state.role = 'member';
  const [allowed, setAllowed] = createSignal(true);
  state.canAccess = allowed;
  render(() => <Crm />);
  const contribution = screen.getByText('Email contribution settings');
  const mounted = state.sourceMounted.mock.calls.map(([name]) => name);
  expect(mounted).toEqual(
    expect.arrayContaining(['stages', 'team settings', 'blocked domains'])
  );
  expect(state.sourceDisposed).not.toHaveBeenCalled();

  setAllowed(false);

  expect(state.sourceDisposed.mock.calls.map(([name]) => name).sort()).toEqual(
    [...mounted].sort()
  );
  expect(state.sourceMounted).toHaveBeenCalledTimes(mounted.length);
  expect(screen.queryByText('Demo')).toBeNull();
  expect(
    screen.queryByRole('switch', { name: 'Keep personal emails out' })
  ).toBeNull();
  expect(screen.getByText('Email contribution settings')).toBe(contribution);
  expect(state.privacyDisposed).not.toHaveBeenCalled();

  setAllowed(true);

  expect(state.sourceMounted).toHaveBeenCalledTimes(mounted.length * 2);
  expect(screen.getByText('Demo')).toBeTruthy();
  expect(state.privacyMounted).toHaveBeenCalledOnce();
  expect(state.privacyDisposed).not.toHaveBeenCalled();
});

it('keeps records and stage settings available without legacy team enablement', () => {
  state.crmEnabled = false;
  render(() => <Crm />);
  expect(screen.getByText('Email contribution settings')).toBeTruthy();
  expect(screen.getByText('Demo')).toBeTruthy();
  expect(screen.queryByRole('switch', { name: 'Team CRM' })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Disable CRM' })).toBeNull();
  expect(state.patch).not.toHaveBeenCalled();
});

it('shows members the stages without letting them change anything', () => {
  state.role = 'member';
  render(() => <Crm />);

  expect(screen.getByText(/Only team admins can change them/)).toBeTruthy();
  expect(screen.getByText('Demo')).toBeTruthy();
  expect(screen.queryByRole('textbox')).toBeNull();
  expect(screen.queryByRole('button', { name: 'Customize' })).toBeNull();
  expect(screen.queryByText('Closed stages')).toBeNull();
});

it('copies the default stages when an admin customizes them', () => {
  render(() => <Crm />);

  fireEvent.click(screen.getByRole('button', { name: 'Customize' }));

  expect(state.replace).toHaveBeenCalledWith(
    [{ label: 'Lead' }, { label: 'Demo' }, { label: 'Customer' }],
    expect.anything()
  );
});

it('renames and deletes customized stages', async () => {
  state.customized = true;
  render(() => <Crm />);

  const demo = screen.getByRole('textbox', { name: 'Rename Demo' });
  fireEvent.input(demo, { target: { value: 'Discovery' } });
  fireEvent.keyDown(demo, { key: 'Enter' });
  expect(state.replace).toHaveBeenLastCalledWith(
    [
      { id: 'lead', label: 'Lead' },
      { id: 'demo', label: 'Discovery' },
      { id: 'customer', label: 'Customer' },
    ],
    expect.anything()
  );

  fireEvent.click(screen.getByRole('button', { name: 'Delete Customer' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Delete' }));
  expect(state.replace).toHaveBeenLastCalledWith(
    [
      { id: 'lead', label: 'Lead' },
      { id: 'demo', label: 'Demo' },
    ],
    expect.anything()
  );
});

it('lets an admin let personal emails in and block a domain', () => {
  state.blocked = ['spam.com'];
  render(() => <Crm />);

  fireEvent.click(
    screen.getByRole('switch', { name: 'Keep personal emails out' })
  );
  expect(state.updateConfig).toHaveBeenCalledWith({
    excludePersonalEmails: false,
  });

  const input = screen.getByRole('textbox', { name: 'Domain to block' });
  fireEvent.input(input, { target: { value: ' Acme.com ' } });
  fireEvent.click(screen.getByRole('button', { name: 'Block' }));
  expect(state.setBlocked).toHaveBeenCalledWith(
    { domain: 'acme.com', blocked: true },
    expect.anything()
  );

  fireEvent.click(screen.getByRole('button', { name: 'Unblock spam.com' }));
  expect(state.setBlocked).toHaveBeenCalledWith(
    { domain: 'spam.com', blocked: false },
    expect.anything()
  );
});

it('shows members the email sync settings without letting them change them', () => {
  state.role = 'member';
  state.blocked = ['spam.com'];
  render(() => <Crm />);

  expect(
    screen.getByRole('switch', { name: 'Keep personal emails out' })
  ).toHaveProperty('disabled', true);
  screen.getByText('spam.com');
  expect(screen.queryByRole('textbox', { name: 'Domain to block' })).toBeNull();
  expect(screen.queryByRole('button', { name: 'Unblock spam.com' })).toBeNull();
});

const SAM = {
  linkId: 'link-sam',
  email: 'sam@acme.example',
  userId: 'macro|sam@acme.example',
  sharing: true,
};

const REMOVAL = {
  id: 'removal-1',
  linkId: 'link-sam',
  mailbox: 'sam@acme.example',
  mailboxUserId: 'macro|sam@acme.example',
  removedBy: 'macro|me@acme.example',
  removedAt: '2026-12-01T12:00:00Z',
  purgeAfter: '2026-12-31T12:00:00Z',
  companies: 2,
  contacts: 3,
};

it('lets an admin remove what only one shared mailbox added, saying it also stops sharing', async () => {
  const user = userEvent.setup();
  state.mailboxes = [
    SAM,
    {
      ...SAM,
      linkId: 'link-kim',
      email: 'kim@acme.example',
      userId: 'macro|kim@acme.example',
      sharing: false,
    },
  ];
  state.preview.mockResolvedValue({
    ok: true,
    value: { mailbox: SAM, companies: 2, contacts: 5, revision: 'r1' },
  });
  state.remove.mockResolvedValue({
    ok: true,
    value: { removalId: 'removal-1', companies: 2, contacts: 5 },
  });
  render(() => <Crm />);

  const section = screen
    .getByRole('heading', { name: 'Shared mailboxes' })
    .closest('section') as HTMLElement;
  within(section).getByText('Shares with CRM');
  within(section).getByText('Stopped sharing');
  await user.click(
    within(section).getByRole('button', {
      name: 'Options for sam@acme.example',
    })
  );
  await user.click(
    await screen.findByRole('menuitem', {
      name: 'Remove what this mailbox added…',
    })
  );
  expect(state.preview).toHaveBeenCalledWith('link-sam');
  const dialog = await screen.findByRole('dialog', {
    name: 'Remove the 2 companies and 5 people only sam@acme.example added?',
  });
  expect(dialog.textContent).toContain(
    'This also stops sharing from this mailbox.'
  );
  await user.click(within(dialog).getByRole('button', { name: 'Remove' }));
  expect(state.remove).toHaveBeenCalledWith({
    preview: expect.objectContaining({ revision: 'r1' }),
    requestKey: expect.any(String),
  });
  expect(state.success).toHaveBeenCalledWith(
    'Moved 2 companies and 5 people to Trash.'
  );
});

it('tells an admin when a mailbox added nothing only it holds', async () => {
  const user = userEvent.setup();
  state.mailboxes = [{ ...SAM, sharing: false }];
  state.preview.mockResolvedValue({
    ok: true,
    value: { mailbox: SAM, companies: 0, contacts: 0, revision: 'r1' },
  });
  render(() => <Crm />);

  await user.click(
    screen.getByRole('button', { name: 'Options for sam@acme.example' })
  );
  await user.click(
    await screen.findByRole('menuitem', {
      name: 'Remove what this mailbox added…',
    })
  );
  expect(state.success).toHaveBeenCalledWith(
    'Nothing only this mailbox added is left to remove.'
  );
  expect(screen.queryByRole('dialog')).toBeNull();
});

it('shows members no shared mailboxes', () => {
  state.role = 'member';
  state.mailboxes = [SAM];
  render(() => <Crm />);

  expect(
    screen.queryByRole('heading', { name: 'Shared mailboxes' })
  ).toBeNull();
});

it('lists removals in the Trash and restores one record from a removal', async () => {
  const user = userEvent.setup();
  state.trash = [REMOVAL];
  state.removal = {
    removal: REMOVAL,
    companies: [
      {
        id: 'company-1',
        name: 'Northwind',
        domain: 'northwind.example',
        contacts: 2,
        hidden: false,
      },
      {
        id: 'company-2',
        name: null,
        domain: 'archived.example',
        contacts: 0,
        hidden: true,
      },
    ],
    contacts: [
      {
        id: 'contact-1',
        name: 'Lee Park',
        email: 'lee@solo.example',
        hidden: false,
      },
    ],
  };
  state.restore.mockResolvedValue({
    ok: true,
    value: {
      counted: true,
      restoredCompanies: 1,
      restoredContacts: 2,
      skippedCompanies: 0,
      skippedContacts: 0,
      remaining: 2,
    },
  });
  render(() => <Crm />);

  const trash = screen
    .getByRole('heading', { name: 'Trash' })
    .closest('section') as HTMLElement;
  within(trash).getByText('From sam@acme.example');
  await user.click(
    within(trash).getByRole('button', {
      name: 'View what was removed from sam@acme.example',
    })
  );

  screen.getByRole('heading', { name: 'From sam@acme.example' });
  screen.getByText('northwind.example · 2 people');
  screen.getByText('Archived');
  screen.getByText('lee@solo.example');
  await user.click(screen.getByRole('button', { name: 'Restore Northwind' }));
  expect(state.restore).toHaveBeenCalledWith({
    removalId: 'removal-1',
    records: [{ type: 'company', id: 'company-1' }],
  });
  expect(state.success).toHaveBeenCalledWith(
    'Restored 1 company and 2 people.'
  );
  // Records are left in the removal, so the page stays.
  screen.getByRole('heading', { name: 'From sam@acme.example' });
});

it('restores a whole removal from the Trash and says what stayed out', async () => {
  const user = userEvent.setup();
  state.trash = [REMOVAL];
  state.restore.mockResolvedValue({
    ok: true,
    value: {
      counted: true,
      restoredCompanies: 1,
      restoredContacts: 3,
      skippedCompanies: 1,
      skippedContacts: 0,
      remaining: 0,
    },
  });
  render(() => <Crm />);

  await user.click(
    screen.getByRole('button', {
      name: 'Restore everything removed from sam@acme.example',
    })
  );
  expect(state.restore).toHaveBeenCalledWith({ removalId: 'removal-1' });
  expect(state.success).toHaveBeenCalledWith(
    'Restored 1 company and 3 people. 1 company stayed out because CRM has their domain or address again.'
  );
});
