import type { CrmTeamSettingsResponse } from '@service-storage/generated/schemas/crmTeamSettingsResponse';
import { QueryClient } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { type Accessor, createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { TeamSource } from '../context/crm-sources';
import type { CrmPermissionRole, CrmTeamRole } from '../core/team-config';
import {
  CRM_TEAM_SETTINGS_QUERY_KEY,
  createRecordDeletionPermission,
} from './team-config';

const SETTINGS: CrmTeamSettingsResponse = {
  edit_stages_role: 'admin',
  move_closed_deals_role: 'admin',
  delete_records_role: 'owner',
  team_views: [],
  default_team_view_id: null,
  legacy_stage_ids: {},
  exclude_personal_emails: false,
};

const roots: (() => void)[] = [];

afterEach(() => {
  for (const dispose of roots.splice(0)) dispose();
});

const query = {
  isPending: false,
  isSuccess: true,
  isLoading: false,
  isError: false,
  refetch: async () => undefined,
};

function teamWith(role: CrmTeamRole): TeamSource {
  return {
    ...query,
    data: {
      team: { id: 'team-1', crm_enabled: true },
      members: [{ user_id: 'user-1', role }],
    },
  };
}

const loadingTeam: TeamSource = {
  ...query,
  data: undefined,
  isPending: true,
  isSuccess: false,
  isLoading: true,
};

function permission(
  team: TeamSource,
  deleteRole: CrmPermissionRole,
  available: Accessor<boolean> = () => true
) {
  let saved: CrmTeamSettingsResponse = {
    ...SETTINGS,
    delete_records_role: deleteRole,
  };
  const storage = { getCrmTeamSettings: vi.fn(async () => ok(saved)) };
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: Infinity } },
  });
  const canDelete = createRoot((dispose) => {
    roots.push(dispose);
    return createRecordDeletionPermission(
      { storage, client },
      () => 'user-1',
      team,
      available
    );
  });
  return {
    canDelete,
    storage,
    client,
    changeDeleteRole: (next: CrmPermissionRole) => {
      saved = { ...saved, delete_records_role: next };
    },
  };
}

const settled = (client: QueryClient) =>
  vi.waitFor(() =>
    expect(client.getQueryState(CRM_TEAM_SETTINGS_QUERY_KEY)?.status).toBe(
      'success'
    )
  );

it.each([
  ['admin', 'owner', false],
  ['owner', 'owner', true],
  ['admin', 'admin', true],
] as const)(
  'lets a team %s delete when the delete role is %s: %s, and nobody before the setting is read',
  async (role, deleteRole, allowed) => {
    const { canDelete, storage, client } = permission(
      teamWith(role),
      deleteRole
    );
    expect(canDelete()).toBe(false);

    await settled(client);
    expect(storage.getCrmTeamSettings).toHaveBeenCalledTimes(1);
    await vi.waitFor(() => expect(canDelete()).toBe(allowed));
  }
);

it('never reads the delete role for a member, who may not delete', async () => {
  const { canDelete, storage } = permission(teamWith('member'), 'admin');
  await Promise.resolve();
  expect(storage.getCrmTeamSettings).not.toHaveBeenCalled();
  expect(canDelete()).toBe(false);
});

it('waits for the team before reading the delete role', async () => {
  const { canDelete, storage } = permission(loadingTeam, 'admin');
  await Promise.resolve();
  expect(storage.getCrmTeamSettings).not.toHaveBeenCalled();
  expect(canDelete()).toBe(false);
});

it('reads the delete role only while Delete is available', async () => {
  const [available, setAvailable] = createSignal(false);
  const { canDelete, storage, client } = permission(
    teamWith('admin'),
    'admin',
    available
  );
  await Promise.resolve();
  expect(storage.getCrmTeamSettings).not.toHaveBeenCalled();
  expect(canDelete()).toBe(false);

  setAvailable(true);
  await settled(client);
  await vi.waitFor(() => expect(canDelete()).toBe(true));
});

it('turns Delete off when a refusal reads a narrowed delete role again', async () => {
  const { canDelete, storage, client, changeDeleteRole } = permission(
    teamWith('admin'),
    'admin'
  );
  await vi.waitFor(() => expect(canDelete()).toBe(true));

  changeDeleteRole('owner');
  await client.invalidateQueries({ queryKey: CRM_TEAM_SETTINGS_QUERY_KEY });

  expect(storage.getCrmTeamSettings).toHaveBeenCalledTimes(2);
  await vi.waitFor(() => expect(canDelete()).toBe(false));
});

it('keeps the read delete role when a later read fails', async () => {
  const { canDelete, storage, client } = permission(teamWith('admin'), 'admin');
  await vi.waitFor(() => expect(canDelete()).toBe(true));

  storage.getCrmTeamSettings.mockRejectedValueOnce(new Error('offline'));
  await client.invalidateQueries({ queryKey: CRM_TEAM_SETTINGS_QUERY_KEY });

  expect(client.getQueryState(CRM_TEAM_SETTINGS_QUERY_KEY)?.status).toBe(
    'error'
  );
  expect(canDelete()).toBe(true);
});
