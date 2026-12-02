import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { afterEach, expect, it, vi } from 'vitest';

const state = vi.hoisted(() => ({
  connectMailbox: vi.fn(),
  mutate: vi.fn(),
  privacyFailed: false,
  policyFailed: false,
  enabled: false,
  mailboxEmail: null as string | null,
  mailboxLinkId: null as string | null,
  openWithSplit: vi.fn(),
  teamDomains: [] as string[],
  archivedTeamDomains: {} as Record<string, string>,
  canRemoveTeamDomains: false,
  preview: vi.fn(),
  remove: vi.fn(),
  success: vi.fn(),
  failure: vi.fn(),
}));

vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false, loading: false }),
}));
vi.mock('@app/observability/flow', () => ({ usePending: () => {} }));
vi.mock('../context/crm-context', () => ({
  useCrmContext: () => ({
    connectMailbox: state.connectMailbox,
    feedback: { success: state.success, failure: state.failure },
    createMailboxRemoval: () => ({
      preview: state.preview,
      remove: state.remove,
    }),
    createNavigation: () => ({ openWithSplit: state.openWithSplit }),
    createEmailPolicy: () => ({
      scope: () => 'team-1',
      query: {
        isPending: false,
        isLoading: false,
        isError: state.policyFailed,
        data: state.policyFailed
          ? undefined
          : { mode: 'all', enabled: false, mailbox_email: state.mailboxEmail },
        refetch: vi.fn(),
      },
    }),
    createEmailPrivacy: () => ({
      query: {
        isPending: false,
        isSuccess: !state.privacyFailed,
        isError: state.privacyFailed,
        data: state.privacyFailed
          ? undefined
          : {
              enabled: state.enabled,
              mailboxEmail: state.mailboxEmail,
              mailboxLinkId: state.mailboxLinkId,
              teamDomains: state.teamDomains,
              personalDomains: [],
              archivedTeamDomains: state.archivedTeamDomains,
              canRemoveTeamDomains: state.canRemoveTeamDomains,
            },
        refetch: vi.fn(),
      },
      update: { isPending: false, mutate: state.mutate },
      createExcludedThreads: vi.fn(),
    }),
  }),
}));

import { CrmEmailPrivacySettings } from './email-privacy';

afterEach(() => {
  cleanup();
  state.connectMailbox.mockReset();
  state.mutate.mockReset();
  state.enabled = false;
  state.privacyFailed = false;
  state.policyFailed = false;
  state.mailboxEmail = null;
  state.mailboxLinkId = null;
  state.openWithSplit.mockReset();
  state.teamDomains = [];
  state.archivedTeamDomains = {};
  state.canRemoveTeamDomains = false;
  state.preview.mockReset();
  state.remove.mockReset();
  state.success.mockReset();
  state.failure.mockReset();
});

const MAILBOX = {
  linkId: 'link-1',
  email: 'sam@acme.example',
  userId: 'macro|sam@acme.example',
  sharing: false,
};

function stopSharing() {
  state.enabled = true;
  state.mailboxEmail = MAILBOX.email;
  state.mailboxLinkId = MAILBOX.linkId;
  state.mutate.mockImplementation(
    (
      variables: { enabled: boolean },
      options?: { onSuccess?: (data: { enabled: boolean }) => void }
    ) => options?.onSuccess?.({ enabled: variables.enabled })
  );
}

it('asks to remove what only the mailbox added once its owner stops sharing, and removes exactly that', async () => {
  stopSharing();
  state.preview.mockResolvedValue({
    ok: true,
    value: { mailbox: MAILBOX, companies: 3, contacts: 12, revision: 'r1' },
  });
  state.remove.mockResolvedValue({
    ok: true,
    value: { removalId: 'removal-1', companies: 3, contacts: 12 },
  });
  const user = userEvent.setup();
  render(() => <CrmEmailPrivacySettings />);

  await user.click(
    screen.getByRole('button', { name: 'Stop sharing my emails' })
  );
  expect(state.preview).toHaveBeenCalledWith('link-1');
  const dialog = await screen.findByRole('dialog', {
    name: 'Also remove the 3 companies and 12 people only your mailbox added?',
  });
  expect(within(dialog).getByRole('button', { name: 'Keep' })).toBeTruthy();

  await user.click(within(dialog).getByRole('button', { name: 'Remove' }));
  // jsdom never ends the closing animation, so the closed dialog stays mounted.
  await waitFor(() => expect(dialog.hasAttribute('data-closed')).toBe(true));
  expect(state.remove).toHaveBeenCalledWith({
    preview: expect.objectContaining({ revision: 'r1', companies: 3 }),
    requestKey: expect.any(String),
  });
  expect(state.success).toHaveBeenCalledWith(
    'Moved 3 companies and 12 people to Trash.'
  );
});

it('keeps everything when its owner chooses Keep', async () => {
  stopSharing();
  state.preview.mockResolvedValue({
    ok: true,
    value: { mailbox: MAILBOX, companies: 1, contacts: 0, revision: 'r1' },
  });
  const user = userEvent.setup();
  render(() => <CrmEmailPrivacySettings />);

  await user.click(
    screen.getByRole('button', { name: 'Stop sharing my emails' })
  );
  const dialog = await screen.findByRole('dialog', {
    name: 'Also remove the 1 company only your mailbox added?',
  });
  await user.click(within(dialog).getByRole('button', { name: 'Keep' }));
  await waitFor(() => expect(dialog.hasAttribute('data-closed')).toBe(true));
  expect(state.remove).not.toHaveBeenCalled();
});

it('asks nothing when the mailbox added nothing only it holds', async () => {
  stopSharing();
  state.preview.mockResolvedValue({
    ok: true,
    value: { mailbox: MAILBOX, companies: 0, contacts: 0, revision: 'r1' },
  });
  const user = userEvent.setup();
  render(() => <CrmEmailPrivacySettings />);

  await user.click(
    screen.getByRole('button', { name: 'Stop sharing my emails' })
  );
  expect(state.preview).toHaveBeenCalledWith('link-1');
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(state.success).not.toHaveBeenCalled();
});

it('asks again with the new counts when what the mailbox added changed before Remove', async () => {
  stopSharing();
  state.preview
    .mockResolvedValueOnce({
      ok: true,
      value: { mailbox: MAILBOX, companies: 2, contacts: 2, revision: 'r1' },
    })
    .mockResolvedValueOnce({
      ok: true,
      value: { mailbox: MAILBOX, companies: 1, contacts: 2, revision: 'r2' },
    });
  state.remove.mockResolvedValueOnce({ ok: false, refusal: 'stale' });
  const user = userEvent.setup();
  render(() => <CrmEmailPrivacySettings />);

  await user.click(
    screen.getByRole('button', { name: 'Stop sharing my emails' })
  );
  await user.click(
    within(await screen.findByRole('dialog')).getByRole('button', {
      name: 'Remove',
    })
  );
  const dialog = await screen.findByRole('dialog', {
    name: 'Also remove the 1 company and 2 people only your mailbox added?',
  });
  expect(within(dialog).getByRole('status').textContent).toBe(
    'What this mailbox added changed since you were asked. These are the new counts.'
  );
  expect(state.success).not.toHaveBeenCalled();
});

it('opens an archived company in this split, or beside it on shift-click, without taking focus', async () => {
  state.canRemoveTeamDomains = true;
  state.teamDomains = ['archived.example.com'];
  state.archivedTeamDomains = { 'archived.example.com': 'company-1' };
  const user = userEvent.setup();
  render(() => <CrmEmailPrivacySettings />);
  const open = screen.getByRole('button', {
    name: 'Open the archived company for archived.example.com',
  });

  await user.click(open);
  expect(state.openWithSplit).toHaveBeenLastCalledWith(
    { type: 'company', id: 'company-1' },
    { activate: true, preferNewSplit: false }
  );
  // Focus moving to the button would let this split take activation back.
  expect(document.activeElement).not.toBe(open);

  await user.keyboard('{Shift>}');
  await user.click(open);
  await user.keyboard('{/Shift}');
  expect(state.openWithSplit).toHaveBeenLastCalledWith(
    { type: 'company', id: 'company-1' },
    { activate: true, preferNewSplit: true }
  );
});

it('offers a keyboard-operable Connect email that starts the mailbox connection without opting in', async () => {
  const user = userEvent.setup();
  render(() => <CrmEmailPrivacySettings />);

  const connect = screen.getByRole('button', { name: 'Connect email' });
  await user.tab();
  expect(document.activeElement).toBe(connect);
  await user.keyboard('{Enter}');

  expect(state.connectMailbox).toHaveBeenCalledTimes(1);
  expect(state.mutate).not.toHaveBeenCalled();
  expect(
    screen.getByRole<HTMLButtonElement>('button', {
      name: 'Share my emails with CRM',
    }).disabled
  ).toBe(true);
});

it('leaves a connected mailbox with sharing off and no Connect email', () => {
  state.mailboxEmail = 'member@example.com';
  state.mailboxLinkId = '00000000-0000-4000-8000-000000000045';
  render(() => <CrmEmailPrivacySettings />);

  screen.getByText('member@example.com');
  screen.getByText('Sharing off');
  expect(screen.queryByRole('button', { name: 'Connect email' })).toBeNull();
  expect(
    screen.getByRole<HTMLButtonElement>('button', {
      name: 'Share my emails with CRM',
    }).disabled
  ).toBe(false);
  expect(state.mutate).not.toHaveBeenCalled();
});

it('puts the opt-in beside the sharing status, before the blacklists', async () => {
  const user = userEvent.setup();
  state.mailboxEmail = 'member@example.com';
  state.mailboxLinkId = '00000000-0000-4000-8000-000000000045';
  render(() => <CrmEmailPrivacySettings />);

  const contribution = within(
    screen
      .getByRole('heading', { name: 'Your email contribution' })
      .closest('section') as HTMLElement
  );
  contribution.getByText('Sharing off');
  const share = contribution.getByRole('button', {
    name: 'Share my emails with CRM',
  });
  await user.tab();
  expect(document.activeElement).toBe(share);
  await user.tab();
  expect(document.activeElement).toBe(
    screen.getByRole('textbox', { name: 'Domain to block for the team' })
  );
});

it('keys Connect email on the linked mailbox, not its address', () => {
  state.mailboxLinkId = '00000000-0000-4000-8000-000000000045';
  render(() => <CrmEmailPrivacySettings />);

  screen.getByText('Sharing off');
  expect(screen.queryByRole('button', { name: 'Connect email' })).toBeNull();
});

it('keeps the sharing status instead of Connect email while sharing is on', () => {
  state.enabled = true;
  render(() => <CrmEmailPrivacySettings />);

  const contribution = within(
    screen
      .getByRole('heading', { name: 'Your email contribution' })
      .closest('section') as HTMLElement
  );
  contribution.getByText('Sharing on');
  expect(screen.queryByRole('button', { name: 'Connect email' })).toBeNull();
  contribution.getByRole('button', { name: 'Stop sharing my emails' });
});

it('keeps the load error and retry without offering Connect email for an unknown mailbox', () => {
  state.privacyFailed = true;
  render(() => <CrmEmailPrivacySettings />);

  screen.getByText('Email settings could not be loaded.');
  screen.getByRole('button', { name: 'Retry' });
  expect(screen.queryByRole('button', { name: 'Connect email' })).toBeNull();
});

it('keeps the policy error alert and the disabled opt-in beside Connect email', () => {
  state.policyFailed = true;
  render(() => <CrmEmailPrivacySettings />);

  expect(screen.getByRole('alert').textContent).toBe(
    'Email settings could not be loaded.'
  );
  expect(
    screen.getByRole<HTMLButtonElement>('button', { name: 'Connect email' })
      .disabled
  ).toBe(false);
  expect(
    screen.getByRole<HTMLButtonElement>('button', {
      name: 'Share my emails with CRM',
    }).disabled
  ).toBe(true);
});
