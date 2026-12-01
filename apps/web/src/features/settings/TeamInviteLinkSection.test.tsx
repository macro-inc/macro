/**
 * @vitest-environment jsdom
 */

import { toast } from '@core/component/Toast/Toast';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TeamInviteLinkSection } from './TeamInviteLinkSection';

const link = vi.hoisted(() => ({
  token: null as string | null,
  // Undefined data with no pending load: the first fetch failed.
  loadFailed: false,
  refetch: vi.fn(),
  create: vi.fn(),
  remove: vi.fn(),
  copied: [] as string[],
}));

vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: vi.fn(), failure: vi.fn() },
}));
vi.mock('@core/util/webOrigin', () => ({
  getWebOrigin: () => 'https://macro.com',
}));
vi.mock('@core/util/dataTransfer', () => ({
  writeClipboardData: async (data: Record<string, string>) => {
    link.copied.push(data['text/plain']);
    return true;
  },
}));
vi.mock('@queries/team/invite-link', () => ({
  useTeamInviteLinkQuery: () => ({
    isPending: false,
    get data() {
      return link.loadFailed ? undefined : { token: link.token };
    },
    refetch: link.refetch,
  }),
  useCreateTeamInviteLinkMutation: () => ({
    isPending: false,
    mutateAsync: link.create,
  }),
  useDeleteTeamInviteLinkMutation: () => ({
    isPending: false,
    mutate: link.remove,
  }),
}));

let motionStyles: HTMLStyleElement;
beforeEach(() => {
  link.token = null;
  link.loadFailed = false;
  link.refetch.mockReset();
  link.refetch.mockResolvedValue(undefined);
  link.copied = [];
  link.create.mockReset();
  link.create.mockResolvedValue('new-456');
  link.remove.mockReset();
  vi.mocked(toast.success).mockReset();
  motionStyles = document.createElement('style');
  // jsdom never fires animation events, so presence would keep closed dialogs mounted.
  motionStyles.textContent =
    '* { transition-duration: 0s; animation-name: none; }';
  document.head.append(motionStyles);
});

afterEach(() => {
  cleanup();
  motionStyles.remove();
});

async function chooseFromSettings(item: string) {
  fireEvent.keyDown(
    screen.getByRole('button', { name: 'Invite link settings' }),
    { key: 'Enter' }
  );
  fireEvent.keyDown(await screen.findByRole('menuitem', { name: item }), {
    key: 'Enter',
  });
}

describe('TeamInviteLinkSection', () => {
  it('creates and copies the first link for anyone who may invite, checking in place', async () => {
    render(() => <TeamInviteLinkSection teamId="team-1" canManage={false} />);

    const button = screen.getByRole('button', { name: 'Create link' });
    fireEvent.click(button);

    expect(link.create).toHaveBeenCalledWith({ teamId: 'team-1' });
    await vi.waitFor(() =>
      expect(link.copied).toEqual([
        'https://macro.com/app/team-invite?link=new-456',
      ])
    );
    await vi.waitFor(() =>
      expect(button.querySelector('[data-copy-feedback]')).not.toBeNull()
    );
    expect(toast.success).not.toHaveBeenCalled();
    expect(
      screen.queryByRole('button', { name: 'Invite link settings' })
    ).toBeNull();
  });

  it('copies the join page for an existing link', async () => {
    link.token = 'abc-123';
    render(() => <TeamInviteLinkSection teamId="team-1" canManage={false} />);

    fireEvent.click(screen.getByRole('button', { name: 'Copy link' }));

    await vi.waitFor(() =>
      expect(link.copied).toEqual([
        'https://macro.com/app/team-invite?link=abc-123',
      ])
    );
    expect(link.create).not.toHaveBeenCalled();
    expect(toast.success).not.toHaveBeenCalled();
    expect(
      screen.queryByRole('button', { name: 'Invite link settings' })
    ).toBeNull();
  });

  it('offers a retry, not a reset, when the link never loaded', () => {
    link.loadFailed = true;
    render(() => <TeamInviteLinkSection teamId="team-1" canManage />);

    expect(screen.queryByRole('button', { name: 'Create link' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));

    expect(link.refetch).toHaveBeenCalled();
    expect(link.create).not.toHaveBeenCalled();
  });

  it('lets admins reset the link after confirming', async () => {
    link.token = 'abc-123';
    render(() => <TeamInviteLinkSection teamId="team-1" canManage />);

    await chooseFromSettings('Reset link');
    expect(link.create).not.toHaveBeenCalled();

    const dialog = await screen.findByRole('dialog');
    const confirm = [...dialog.querySelectorAll('button')].find(
      (button) => button.textContent === 'Reset link'
    );
    fireEvent.click(confirm!);

    expect(link.create).toHaveBeenCalledWith({ teamId: 'team-1' });
    // The dialog closes, so the new link's copy is announced.
    await vi.waitFor(() =>
      expect(toast.success).toHaveBeenCalledWith('Invite link copied')
    );
    expect(link.copied).toEqual([
      'https://macro.com/app/team-invite?link=new-456',
    ]);
  });

  it('lets admins turn the link off after confirming', async () => {
    link.token = 'abc-123';
    render(() => <TeamInviteLinkSection teamId="team-1" canManage />);

    await chooseFromSettings('Turn off');
    expect(link.remove).not.toHaveBeenCalled();
    const dialog = await screen.findByRole('dialog');
    const confirm = [...dialog.querySelectorAll('button')].find(
      (button) => button.textContent === 'Turn off'
    );
    fireEvent.click(confirm!);

    expect(link.remove).toHaveBeenCalledWith({ teamId: 'team-1' });
  });
});
