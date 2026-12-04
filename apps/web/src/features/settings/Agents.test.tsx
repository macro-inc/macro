/**
 * @vitest-environment jsdom
 */

import { runSplitBack } from '@components/app/split-layout/back-interceptor';
import { Model } from '@core/component/AI/constant/model';
import { useAgentModelsQueries } from '@queries/agents/models';
import { useRunnableHarnessesQuery } from '@queries/harnesses/harnesses';
import type { LoadAgentModelsResponse } from '@service-agent-harness/generated/schemas';
import type { Harness } from '@service-storage/client';
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import {
  QueryClient,
  QueryClientProvider,
  useQuery,
} from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createSignal, Suspense } from 'solid-js';
import { createStore } from 'solid-js/store';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { Agents } from './Agents';
import {
  agentSettingsRequest,
  requestAgentDetail,
  requestAgentPermissions,
  requestCreateAgent,
} from './agentSettingsState';
import {
  chooseModelOption,
  chooseSelectOption,
  modelOptions,
  selectOptions,
} from './tests/select-helpers';

const device = vi.hoisted(() => ({ touch: false }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => device.touch,
}));
const agentsPageProps = {
  onCursor: vi.fn(),
  onSetUpRuntime: vi.fn(),
  onManageRuntimes: vi.fn(),
};

// The real Lexical surface has its own Markdown round-trip suite.
vi.mock('./computers/views/agent-computer-entry', () => ({
  RunOnComputerRow: () => null,
  ComputerWhereItRuns: (props: { harnessId: string; checked: boolean }) => (
    <div
      data-testid="computer-where-it-runs"
      data-harness-id={props.harnessId}
      data-checked={String(props.checked)}
    />
  ),
}));

vi.mock('./components/instructions-editor', () => ({
  AgentInstructionsEditor: (props: {
    markdown: string;
    disabled?: boolean;
    onChange: (markdown: string) => void;
  }) => (
    <textarea
      aria-label="Instructions"
      disabled={props.disabled}
      value={props.markdown}
      onInput={(event) => props.onChange(event.currentTarget.value)}
    />
  ),
}));

// Covered by its own suite; it owns a live query.
vi.mock('./components/coding-preferences-setting', () => ({
  CodingPreferencesSetting: () => null,
}));
vi.mock('./components/auto-archive-setting', () => ({
  AutoArchiveSetting: () => null,
}));

// The permissions panel has its own suite; here only its entry points. The
// flag is a signal, so a test can turn it off under an open panel.
const [permissionsFlag, setPermissionsFlag] = createSignal(false);
const permissionMocks = vi.hoisted(() => ({
  served: true,
  teamServed: true,
  applyDraft: vi.fn(),
}));
vi.mock('@app/features/agent-permissions', () => ({
  refusalMessage: () => undefined,
  useTeamPermissionsAvailable: (teamId: () => string | undefined) => () =>
    permissionsFlag() && permissionMocks.teamServed && teamId() !== undefined,
  TeamPermissionsPanel: (props: { teamId: string }) => (
    <section aria-label="Team default permissions panel">
      Team permissions of {props.teamId}
    </section>
  ),
  applyPermissionsDraft: permissionMocks.applyDraft,
  EditAgentPermissions: (props: { agentId: string; agentName: string }) => (
    <section aria-label={`Permissions of ${props.agentName}`}>
      Editor permissions of {props.agentName} ({props.agentId})
    </section>
  ),
  NewAgentPermissions: (props: {
    share: 'Private' | 'Team';
    draft: (read: () => unknown) => void;
  }) => {
    props.draft(() => ({
      mode: 'own',
      sourcePolicyId: `default-${props.share}`,
      changes: [],
    }));
    return <section aria-label="New agent permissions">{props.share}</section>;
  },
  useAgentPermissionsFlag: () => permissionsFlag,
  useAgentPermissionsAvailable: () => () =>
    permissionsFlag() && permissionMocks.served,
  AgentPermissionsPanel: (props: {
    agentId: string;
    agentName: string;
    focus?: { group: string };
  }) => (
    <section aria-label={`Permissions of ${props.agentName}`}>
      Permissions panel of {props.agentName} ({props.agentId})
      {props.focus ? ` at ${props.focus.group}` : ''}
    </section>
  ),
}));

const [searchParams, updateSearchParams] = createStore<{
  createAgent?: string;
}>({});
const setSearchParams = vi.fn((next: { createAgent?: string }) =>
  updateSearchParams(next)
);

vi.mock('@solidjs/router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@solidjs/router')>()),
  useSearchParams: () => [searchParams, setSearchParams],
}));

const cursorMocks = vi.hoisted(() => ({
  status: {
    isSuccess: true,
    isError: false,
    data: {
      registered: false,
      updatedAt: null as string | null,
    },
  },
}));

const agentMocks = vi.hoisted(() => ({
  query: {
    isSuccess: true,
    isPending: false,
    data: [] as unknown[],
    isError: false,
  },
  create: vi.fn(),
  delete: vi.fn(),
  update: vi.fn(),
  toastSuccess: vi.fn(),
  toastFailure: vi.fn(),
  currentUserId: 'macro|user@example.com',
  currentTeam: { team: { id: 'team-1' } } as { team: { id: string } } | null,
  isTeamOwner: false,
  isTeamAdmin: false,
}));

const avatarMocks = vi.hoisted(() => ({ upload: vi.fn() }));
vi.mock('@queries/agents/avatar', () => ({
  useUploadAgentAvatarMutation: () => ({ mutateAsync: avatarMocks.upload }),
}));

const apiKeyMocks = vi.hoisted(() => ({
  query: {
    isSuccess: true,
    data: undefined as
      | {
          key?: { provider: string; updatedAt: string } | null;
          planAllows: boolean;
        }
      | undefined,
  },
  save: vi.fn(),
  remove: vi.fn(),
}));
vi.mock('@queries/agents/agent-api-key', () => ({
  useAgentApiKeyQuery: () => apiKeyMocks.query,
  saveAgentApiKey: apiKeyMocks.save,
  removeAgentApiKey: apiKeyMocks.remove,
}));

vi.mock('@queries/auth/cursor-api-key', () => ({
  useCursorApiKeyStatusQuery: () => cursorMocks.status,
}));

const modelMocks = vi.hoisted(() => ({
  queries: {} as Record<
    string,
    {
      data?: {
        status: 'available' | 'unsupported';
        currentModel?: string | null;
        models: { id: string; name: string; description?: string | null }[];
      };
      isPending: boolean;
      isError: boolean;
      isSuccess: boolean;
      refetch: ReturnType<typeof vi.fn>;
    }
  >,
}));

function modelTargetKey(target: {
  harness: string;
  harnessId?: string;
}): string {
  return `${target.harness}:${target.harnessId ?? ''}`;
}

function successfulModels(
  models: { id: string; name: string; description?: string }[],
  currentModel = models[0]?.id
) {
  return {
    data: {
      status: 'available' as const,
      currentModel,
      models,
    },
    isPending: false,
    isError: false,
    isSuccess: true,
    refetch: vi.fn(),
  };
}

vi.mock('@queries/agents/models', async (importOriginal) => {
  const actual =
    await importOriginal<typeof import('@queries/agents/models')>();
  return {
    ...actual,
    useAgentModelsQueries: vi.fn(
      (targets: () => { harness: string; harnessId?: string }[]) =>
        targets().map(
          (target) =>
            modelMocks.queries[modelTargetKey(target)] ?? {
              isPending: true,
              isError: false,
              isSuccess: false,
              refetch: vi.fn(),
            }
        )
    ),
  };
});

const harnessMocks = vi.hoisted(() => ({
  query: {
    isSuccess: true,
    isPending: false,
    data: [] as unknown[],
  },
}));

vi.mock('@queries/harnesses/harnesses', () => ({
  useRunnableHarnessesQuery: vi.fn(() => harnessMocks.query),
}));

vi.mock('@queries/agents/agents', () => ({
  useAgentsQuery: () => agentMocks.query,
  useCreateAgentMutation: () => ({
    mutateAsync: agentMocks.create,
    isPending: false,
  }),
  useDeleteAgentMutation: () => ({
    mutateAsync: agentMocks.delete,
    isPending: false,
  }),
  useUpdateAgentMutation: () => ({
    mutateAsync: agentMocks.update,
    isPending: false,
  }),
}));

vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    data: agentMocks.currentTeam,
    isSuccess: true,
  }),
  useIsTeamOwner: () => () => agentMocks.isTeamOwner,
  useIsTeamAdmin: () => () => agentMocks.isTeamAdmin,
}));

vi.mock('@core/context/user', () => ({
  useUserId: () => () => agentMocks.currentUserId,
}));

vi.mock('@core/component/Toast/Toast', () => ({
  toast: {
    success: agentMocks.toastSuccess,
    failure: agentMocks.toastFailure,
  },
}));

vi.mock('@core/context/channels', async () => {
  const { directoryChannel } = await import(
    '@queries/channel/tests/directory-channel'
  );
  const channels = [
    directoryChannel('channel-general', {
      name: 'general',
      channelType: 'private',
    }),
    directoryChannel('channel-engineering', {
      name: 'engineering',
      channelType: 'team',
    }),
  ];
  return { useChannelDirectory: () => ({ channels: () => channels }) };
});

const connectorMocks = vi.hoisted(() => ({
  connected: [] as string[],
  connect: vi.fn(),
  catalog: [
    {
      key: 'app/linear',
      slug: 'linear',
      name: 'Linear',
      description: 'Issue tracking',
      iconUrl: null,
      categories: [],
    },
    {
      key: 'app/notion',
      slug: 'notion',
      name: 'Notion',
      description: 'Docs and wikis',
      iconUrl: null,
      categories: [],
    },
  ],
}));

vi.mock('@queries/connectors', async () => {
  const { createSignal } = await import('solid-js');
  return {
    appConnectorKey: (slug: string) => `app/${slug}`,
    useConnectors: () => ({
      connectedApps: () => new Set(connectorMocks.connected),
      ready: () => true,
    }),
    useConnectorCatalogIconsQuery: () => ({
      isPending: false,
      data: new Map(),
    }),
    createConnectorCatalogSearch: (exclude: () => ReadonlySet<string>) => {
      const [searchInput, setSearchInput] = createSignal('');
      const entries = () => {
        const term = searchInput().trim().toLowerCase();
        return connectorMocks.catalog.filter(
          (entry) =>
            entry.name.toLowerCase().includes(term) &&
            !exclude().has(entry.slug)
        );
      };
      return {
        searchInput,
        onSearchInput: (value: string) => setSearchInput(value),
        search: searchInput,
        entries,
        query: {
          isFetching: false,
          isFetchingNextPage: false,
          hasNextPage: false,
          isError: false,
          fetchNextPage: vi.fn(),
          refetch: vi.fn(),
        },
      };
    },
    connectConnector: connectorMocks.connect,
  };
});

beforeAll(() => {
  vi.stubGlobal('scrollTo', vi.fn());
});

beforeEach(() => {
  device.touch = false;
  setPermissionsFlag(false);
  permissionMocks.served = true;
  permissionMocks.teamServed = true;
  avatarMocks.upload.mockReset();
  apiKeyMocks.query.data = undefined;
  apiKeyMocks.save.mockReset();
  apiKeyMocks.remove.mockReset();
  avatarMocks.upload.mockResolvedValue('https://static.example/avatar.png');
  updateSearchParams({ createAgent: undefined });
  setSearchParams.mockClear();
  cursorMocks.status.data = {
    registered: false,
    updatedAt: null,
  };
  agentMocks.query.data = [];
  agentMocks.query.isError = false;
  agentMocks.create.mockResolvedValue({ bot: { id: 'created-agent' } });
  agentMocks.delete.mockResolvedValue(undefined);
  agentMocks.update.mockResolvedValue(undefined);
  agentMocks.currentUserId = 'macro|user@example.com';
  agentMocks.currentTeam = { team: { id: 'team-1' } };
  agentMocks.isTeamOwner = false;
  agentMocks.isTeamAdmin = false;
  harnessMocks.query.data = [];
  connectorMocks.connected = [];
  connectorMocks.connect.mockReset();
  connectorMocks.connect.mockImplementation(async (args: { key: string }) => {
    connectorMocks.connected = [
      ...connectorMocks.connected,
      args.key.replace(/^app\//, ''),
    ];
    return 'connected';
  });
  modelMocks.queries = {
    'in-memory:': successfulModels([
      { id: Model.sonnet55, name: 'Claude Sonnet 4.5' },
      { id: Model.opus55, name: 'Claude Opus 4.5' },
    ]),
  };
});

const MACROD_HARNESS = {
  allow_permission_bypass: false,
  id: '3f1c9d2e-8a4b-4c5d-9e6f-1a2b3c4d5e6f',
  kind: 'macrod',
  name: 'Dev box',
  owner: { type: 'user', user_id: 'macro|user@example.com' },
  created_by: 'macro|user@example.com',
  created_at: '2026-08-27T12:00:00Z',
  updated_at: '2026-08-27T12:00:00Z',
  connected: true,
  last_connected_at: '2026-08-27T12:34:00Z',
  access: 'owner',
  shared_team_ids: [],
} satisfies Harness;

describe('Agents', () => {
  it('returns from a phone agent editor to its list before navigating away', () => {
    device.touch = true;
    updateSearchParams({ createAgent: 'true' });
    render(() => <Agents {...agentsPageProps} />);
    expect(screen.getByRole('region', { name: 'New agent' })).toBeTruthy();
    const goBack = vi.fn();
    expect(runSplitBack({ canGoBack: () => true, goBack })).toBe(true);
    expect(screen.queryByRole('region', { name: 'New agent' })).toBeNull();
    expect(goBack).not.toHaveBeenCalled();
  });
  it('opens the new-agent form from a link and clears the action on cancel', () => {
    updateSearchParams({ createAgent: 'true' });
    render(() => <Agents {...agentsPageProps} />);
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(
      within(dialog).getByRole('button', { name: 'Create agent' })
    ).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    expect(setSearchParams).toHaveBeenCalledWith(
      { createAgent: undefined },
      { replace: true }
    );
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it.each(['success', 'error'] as const)(
    'keeps settings visible while Cursor models load and after %s',
    async (outcome) => {
      cursorMocks.status.data.registered = true;
      let resolveModels!: (models: LoadAgentModelsResponse) => void;
      let rejectModels!: (error: Error) => void;
      const response = new Promise<LoadAgentModelsResponse>(
        (resolve, reject) => {
          resolveModels = resolve;
          rejectModels = reject;
        }
      );
      const client = new QueryClient({
        defaultOptions: { queries: { retry: false } },
      });
      // The agent list asks first, for no runtimes: no agent is on `default`.
      vi.mocked(useAgentModelsQueries).mockImplementationOnce(() => []);
      vi.mocked(useAgentModelsQueries).mockImplementationOnce((targets) =>
        targets().map((target) =>
          useQuery(() => ({
            queryKey: ['pending-models', target.harness],
            queryFn: () =>
              target.harness === 'cursor'
                ? response
                : Promise.resolve(successfulModels([]).data),
          }))
        )
      );
      const view = render(() => (
        <QueryClientProvider client={client}>
          <Suspense fallback={<p>Settings suspended</p>}>
            <Agents {...agentsPageProps} />
          </Suspense>
        </QueryClientProvider>
      ));
      fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
      fireEvent.click(screen.getByRole('radio', { name: 'In Cursor' }));
      expect(screen.queryByText('Settings suspended')).toBeNull();
      expect(screen.getByText('Loading models…')).toBeTruthy();
      expect(
        (screen.getByLabelText('Default model') as HTMLButtonElement).disabled
      ).toBe(true);

      if (outcome === 'error') {
        rejectModels(new Error('Cursor is unavailable'));
        await waitFor(() =>
          expect(
            screen.getByText(/Could not load models for Cursor/)
          ).toBeTruthy()
        );
        expect(screen.queryByText('Settings suspended')).toBeNull();
        expect(
          screen.getByRole('button', { name: 'Retry models for Cursor' })
        ).toBeTruthy();
      } else {
        resolveModels({
          status: 'available',
          currentModel: 'loaded-model',
          models: [
            {
              id: 'loaded-model',
              name: 'Loaded Model',
              group: 'Cursor',
            },
          ],
        });
        await waitFor(() =>
          expect(screen.getByText('Loaded Model')).toBeTruthy()
        );
        expect(screen.queryByText('Settings suspended')).toBeNull();
        expect(
          (screen.getByLabelText('Default model') as HTMLButtonElement).disabled
        ).toBe(false);
      }
      view.unmount();
      client.clear();
    }
  );

  it('lists the built-in global Macro agent as a team agent', () => {
    render(() => <Agents {...agentsPageProps} />);

    const list = screen.getByRole('region', { name: 'Your agents' });

    expect(within(list).getByText('Macro')).toBeTruthy();
    expect(
      within(list)
        .getAllByText(/^@/)
        .map((tag) => tag.textContent)
    ).toEqual(['@macro']);
    expect(within(list).getByText('Team')).toBeTruthy();
    expect(
      within(list).getByText('In Macro · Sonnet 5.5 · All channels')
    ).toBeTruthy();
    expect(
      within(list).queryByRole('button', { name: 'Delete Macro' })
    ).toBeNull();
    expect(
      within(list).queryByRole('button', { name: 'Edit Macro' })
    ).toBeNull();
  });

  it('shows loading and error states in the agent list', () => {
    agentMocks.query.isPending = true;
    agentMocks.query.isSuccess = false;
    try {
      const view = render(() => <Agents {...agentsPageProps} />);
      expect(
        within(screen.getByRole('region', { name: 'Your agents' })).getByText(
          'Loading agents…'
        )
      ).toBeTruthy();
      view.unmount();

      agentMocks.query.isPending = false;
      agentMocks.query.isError = true;
      render(() => <Agents {...agentsPageProps} />);
      expect(
        within(screen.getByRole('region', { name: 'Your agents' })).getByText(
          'Could not load your agents. Try refreshing this page.'
        )
      ).toBeTruthy();
    } finally {
      agentMocks.query.isPending = false;
      agentMocks.query.isSuccess = true;
    }
  });

  it('offers Cursor and own-agent setup above the list', () => {
    const onCursor = vi.fn();
    const onSetUpRuntime = vi.fn();
    const onManageRuntimes = vi.fn();
    const view = render(() => (
      <Agents
        onCursor={onCursor}
        onSetUpRuntime={onSetUpRuntime}
        onManageRuntimes={onManageRuntimes}
      />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'Connect Cursor' }));
    expect(onCursor).toHaveBeenCalledOnce();
    fireEvent.click(
      screen.getByRole('button', { name: 'Set up your own agent' })
    );
    expect(onSetUpRuntime).toHaveBeenCalledOnce();
    view.unmount();

    cursorMocks.status.data.registered = true;
    harnessMocks.query.data = [MACROD_HARNESS];
    render(() => (
      <Agents
        onCursor={onCursor}
        onSetUpRuntime={onSetUpRuntime}
        onManageRuntimes={onManageRuntimes}
      />
    ));
    fireEvent.click(screen.getByRole('button', { name: 'Manage Cursor' }));
    expect(onCursor).toHaveBeenCalledTimes(2);
    fireEvent.click(
      screen.getByRole('button', { name: 'Manage paired machines' })
    );
    expect(onManageRuntimes).toHaveBeenCalledOnce();
  });

  it('groups server agents into team and private sections', () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          description: 'Finds and fixes bugs.',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'all',
        channel_ids: [],
      },
      {
        bot: {
          id: 'agent-2',
          kind: 'owned',
          owner: { type: 'team', team_id: 'team-1' },
          name: 'Release helper',
          handle: 'release-helper',
          description: 'Coordinates releases.',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Keep releases moving.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'selected',
        channel_ids: ['channel-engineering'],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);

    const list = screen.getByRole('region', { name: 'Your agents' });

    // Macro first, then team agents, then private agents.
    expect(
      within(list)
        .getAllByText(/^@/)
        .map((tag) => tag.textContent)
    ).toEqual(['@macro', '@release-helper', '@bug-fixer']);
    expect(within(list).queryByText('Coordinates releases.')).toBeNull();
    expect(within(list).queryByText('Finds and fixes bugs.')).toBeNull();

    const releaseRow = within(list).getByText('Release helper').parentElement
      ?.parentElement as HTMLElement;
    expect(within(releaseRow).getByText('Team')).toBeTruthy();
    expect(
      within(releaseRow).getByText('In Macro · Sonnet 5.5 · #engineering')
    ).toBeTruthy();

    const bugFixerRow = within(list).getByText('Bug fixer').parentElement
      ?.parentElement as HTMLElement;
    expect(within(bugFixerRow).getByText('Private')).toBeTruthy();
    expect(
      within(bugFixerRow).getByText('In Macro · Sonnet 5.5 · All channels')
    ).toBeTruthy();
  });

  it('says where each listed agent runs', () => {
    cursorMocks.status.data.registered = true;
    harnessMocks.query.data = [MACROD_HARNESS];
    const owner = { type: 'user', user_id: 'macro|user@example.com' };
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-cursor',
          kind: 'owned',
          owner,
          name: 'Cursor helper',
          handle: 'cursor-helper',
          has_agent: true,
        },
        instructions: '',
        harness: 'cursor',
        default_model: 'cursor-small',
        channel_scope: 'all',
        channel_ids: [],
      },
      {
        bot: {
          id: 'agent-macrod',
          kind: 'owned',
          owner,
          name: 'Harness helper',
          handle: 'harness-helper',
          has_agent: true,
        },
        instructions: '',
        harness: 'macrod',
        harness_id: MACROD_HARNESS.id,
        default_model: 'codex',
        channel_scope: 'all',
        channel_ids: [],
      },
      {
        bot: {
          id: 'agent-gone',
          kind: 'owned',
          owner,
          name: 'Orphaned helper',
          handle: 'orphaned-helper',
          has_agent: true,
        },
        instructions: '',
        harness: 'macrod',
        harness_id: 'removed-harness',
        default_model: 'codex',
        channel_scope: 'all',
        channel_ids: [],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);
    const list = screen.getByRole('region', { name: 'Your agents' });

    expect(
      within(list).getByText('In Cursor · cursor-small · All channels')
    ).toBeTruthy();
    expect(
      within(list).getByText('On your machine · Dev box · codex · All channels')
    ).toBeTruthy();
    expect(
      within(list).getByText('Disconnected machine · codex · All channels')
    ).toBeTruthy();
  });

  it("names the model a machine's default choice runs", () => {
    harnessMocks.query.data = [MACROD_HARNESS];
    modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels([
      { id: 'default', name: 'Default (recommended)', description: 'Opus 4.8' },
      { id: 'sonnet', name: 'Sonnet', description: 'Sonnet 4.6' },
    ]);
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-default',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Default helper',
          handle: 'default-helper',
          has_agent: true,
        },
        instructions: '',
        harness: 'macrod',
        harness_id: MACROD_HARNESS.id,
        default_model: 'default',
        channel_scope: 'all',
        channel_ids: [],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);
    const list = screen.getByRole('region', { name: 'Your agents' });

    expect(
      within(list).getByText(
        'On your machine · Dev box · Opus 4.8 (default) · All channels'
      )
    ).toBeTruthy();
  });

  it('does not list a coworker private agent in Settings', () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-shared',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|coworker@example.com' },
          name: 'Shared Reviewer',
          handle: 'shared-reviewer',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Review pull requests.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'selected',
        channel_ids: ['channel-engineering'],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);

    expect(screen.queryByText('Shared Reviewer')).toBeNull();
    expect(
      within(screen.getByRole('region', { name: 'Your agents' }))
        .getAllByText(/^@/)
        .map((tag) => tag.textContent)
    ).toEqual(['@macro']);
  });

  it("does not list another team's mentionable agent in Settings", () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-other-team',
          kind: 'owned',
          owner: { type: 'team', team_id: 'team-other' },
          name: 'Other Team Helper',
          handle: 'other-team-helper',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Help the other team.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'selected',
        channel_ids: ['channel-engineering'],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);

    expect(screen.queryByText('Other Team Helper')).toBeNull();
  });

  it('uploads a team agent avatar before saving and retains it when reopened', async () => {
    const originalAvatar = 'https://static.example/original.png';
    const uploadedAvatar = 'https://static.example/avatar.png';
    const existing = {
      bot: {
        id: 'agent-1',
        kind: 'owned',
        owner: { type: 'team', team_id: 'team-1' },
        name: 'Grungus',
        handle: 'grungus',
        has_agent: true,
        avatar_url: originalAvatar,
      },
      instructions: 'Help the team.',
      harness: 'in-memory',
      default_model: Model.sonnet55,
      channel_scope: 'all',
      channel_ids: [],
    };
    agentMocks.query.data = [existing];
    let finishUpload!: (url: string) => void;
    avatarMocks.upload.mockImplementation(
      () =>
        new Promise<string>((resolve) => {
          finishUpload = resolve;
        })
    );
    agentMocks.update.mockImplementation(
      async (params: { avatarUrl: string }) => {
        existing.bot.avatar_url = params.avatarUrl;
      }
    );
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Grungus' }));
    const form = screen.getByRole('region', { name: 'Edit agent' });
    const file = new File(['avatar'], 'avatar.png', { type: 'image/png' });
    fireEvent.change(form.querySelector('input[type="file"]')!, {
      target: { files: [file] },
    });
    expect(avatarMocks.upload).toHaveBeenCalledWith(file);
    expect(screen.getByRole('button', { name: 'Save changes' })).toHaveProperty(
      'disabled',
      true
    );
    expect(screen.getByRole('button', { name: 'Uploading…' })).toHaveProperty(
      'disabled',
      true
    );
    expect(
      screen.getByRole('img', { name: 'Grungus avatar' }).getAttribute('src')
    ).toBe(originalAvatar);

    finishUpload(uploadedAvatar);
    await waitFor(() =>
      expect(
        screen.getByRole('button', { name: 'Save changes' })
      ).toHaveProperty('disabled', false)
    );
    fireEvent.click(screen.getByRole('button', { name: 'Save changes' }));
    await waitFor(() =>
      expect(agentMocks.update).toHaveBeenCalledWith(
        expect.objectContaining({ avatarUrl: uploadedAvatar, teamId: 'team-1' })
      )
    );
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Edit Grungus' })).toBeTruthy()
    );
    fireEvent.click(screen.getByRole('button', { name: 'Edit Grungus' }));
    expect(
      screen.getByRole('img', { name: 'Grungus avatar' }).getAttribute('src')
    ).toBe(uploadedAvatar);
  });

  it('reports avatar upload failures and allows retrying without losing the form', async () => {
    avatarMocks.upload.mockRejectedValueOnce(
      new Error('Failed to upload file')
    );
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
    fireEvent.input(screen.getByLabelText('Name'), {
      target: { value: 'Grungus' },
    });
    const input = screen
      .getByRole('region', { name: 'New agent' })
      .querySelector('input[type="file"]')!;
    const file = new File(['avatar'], 'avatar.png', { type: 'image/png' });
    fireEvent.change(input, { target: { files: [file] } });
    await waitFor(() =>
      expect(agentMocks.toastFailure).toHaveBeenCalledWith(
        'Failed to upload file'
      )
    );
    expect(screen.getByLabelText('Name')).toHaveProperty('value', 'Grungus');
    expect(screen.getByRole('button', { name: 'Upload' })).toHaveProperty(
      'disabled',
      false
    );
    fireEvent.change(input, { target: { files: [file] } });
    await waitFor(() =>
      expect(
        screen.getByRole('img', { name: 'Grungus avatar' }).getAttribute('src')
      ).toBe('https://static.example/avatar.png')
    );
  });

  it('edits and persists an existing agent through the agents API', async () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          description: 'Finds and fixes bugs.',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'selected',
        channel_ids: ['channel-engineering'],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(screen.getByRole('heading', { name: 'Edit agent' })).toBeTruthy();
    expect(within(dialog).getByLabelText('Name')).toHaveProperty(
      'value',
      'Bug fixer'
    );
    expect(within(dialog).getByLabelText('@tag')).toHaveProperty(
      'value',
      'bug-fixer'
    );
    fireEvent.click(within(dialog).getByRole('button', { name: 'Show' }));
    expect(within(dialog).getByLabelText('Specific channels')).toHaveProperty(
      'checked',
      true
    );

    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Bug resolver' },
    });
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Save changes' })
    );

    await waitFor(() => {
      expect(agentMocks.update).toHaveBeenCalledWith({
        agentId: 'agent-1',
        autoAcceptPermissions: true,
        isCoding: false,
        avatarUrl: undefined,
        channelIds: ['channel-engineering'],
        channelScope: 'selected',
        defaultModel: Model.sonnet55,
        description: 'Finds and fixes bugs.',
        handle: 'bug-fixer',
        harness: 'in-memory',
        name: 'Bug resolver',
        instructions: 'Fix the root cause.',
        mcp: { scope: 'owner_connections' },
        teamId: undefined,
      });
      expect(agentMocks.toastSuccess).not.toHaveBeenCalled();
      expect(screen.queryByRole('dialog')).toBeNull();
    });
  });

  it("opens an agent's editor when asked to from its user card", () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'all',
        channel_ids: [],
      },
    ];
    requestAgentDetail('agent-1');

    render(() => <Agents {...agentsPageProps} />);

    expect(screen.getByRole('heading', { name: 'Edit agent' })).toBeTruthy();
    expect(agentSettingsRequest()).toBeUndefined();
  });

  describe('permissions', () => {
    const ownAgent = {
      bot: {
        id: 'agent-1',
        kind: 'owned',
        owner: { type: 'user', user_id: 'macro|user@example.com' },
        name: 'Bug fixer',
        handle: 'bug-fixer',
        has_agent: true,
        created_at: '2026-08-27T12:00:00Z',
        updated_at: '2026-08-27T12:00:00Z',
      },
      instructions: 'Fix the root cause.',
      harness: 'in-memory',
      default_model: Model.sonnet55,
      channel_scope: 'all',
      channel_ids: [],
    };

    const panel = (name: string) =>
      screen.queryByRole('region', { name: `Permissions of ${name}` });

    // jsdom has no layout; a link scrolls the row into view.
    beforeEach(() => {
      Element.prototype.scrollIntoView = vi.fn();
    });

    it("expands Macro's permissions inline under its row", () => {
      setPermissionsFlag(true);
      render(() => <Agents {...agentsPageProps} />);
      const toggle = screen.getByRole('button', {
        name: "Macro's permissions",
      });
      expect(toggle.getAttribute('aria-expanded')).toBe('false');
      fireEvent.click(toggle);
      expect(toggle.getAttribute('aria-expanded')).toBe('true');
      // The Macro persona's permissions are the new Macro bot's.
      expect(panel('Macro')?.textContent).toContain(
        '00000000-0000-0000-0000-00000000a2a2'
      );
      // The list stays: the panel is under the row, not a page.
      expect(screen.getByRole('heading', { name: 'Your agents' })).toBeTruthy();
      fireEvent.click(toggle);
      expect(panel('Macro')).toBeNull();
    });

    it("expands an agent's permissions, one row at a time", () => {
      setPermissionsFlag(true);
      agentMocks.query.data = [ownAgent];
      render(() => <Agents {...agentsPageProps} />);
      fireEvent.click(
        screen.getByRole('button', { name: "Bug fixer's permissions" })
      );
      expect(panel('Bug fixer')?.textContent).toContain('agent-1');
      fireEvent.click(
        screen.getByRole('button', { name: "Macro's permissions" })
      );
      expect(panel('Macro')).toBeTruthy();
      expect(panel('Bug fixer')).toBeNull();
    });

    it("hides Macro's Permissions when the API has none for it", () => {
      setPermissionsFlag(true);
      permissionMocks.served = false;
      agentMocks.query.data = [ownAgent];
      render(() => <Agents {...agentsPageProps} />);
      expect(
        screen.queryByRole('button', { name: "Macro's permissions" })
      ).toBeNull();
      // An agent the viewer manages always has permissions; its panel says
      // so itself if the API has none.
      expect(
        screen.getByRole('button', { name: "Bug fixer's permissions" })
      ).toBeTruthy();
    });

    it('scrolls a linked row into view once, not again after the editor', () => {
      setPermissionsFlag(true);
      agentMocks.query.data = [ownAgent];
      requestAgentPermissions('agent-1');
      render(() => <Agents {...agentsPageProps} />);
      expect(Element.prototype.scrollIntoView).toHaveBeenCalledTimes(1);
      fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));
      fireEvent.click(screen.getByRole('button', { name: /Back/ }));
      expect(panel('Bug fixer')).toBeTruthy();
      expect(Element.prototype.scrollIntoView).toHaveBeenCalledTimes(1);
    });

    it('hides Permissions and an open panel when the flag turns off', () => {
      setPermissionsFlag(true);
      agentMocks.query.data = [ownAgent];
      render(() => <Agents {...agentsPageProps} />);
      fireEvent.click(
        screen.getByRole('button', { name: "Bug fixer's permissions" })
      );
      expect(panel('Bug fixer')).toBeTruthy();
      setPermissionsFlag(false);
      expect(panel('Bug fixer')).toBeNull();
      expect(screen.queryByRole('button', { name: /'s permissions$/ })).toBe(
        null
      );
    });

    it('shows the permissions inside the agent editor', () => {
      setPermissionsFlag(true);
      agentMocks.query.data = [ownAgent];
      render(() => <Agents {...agentsPageProps} />);
      fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));
      expect(panel('Bug fixer')?.textContent).toContain('agent-1');
    });

    it('shows the team default row to a member and expands it', () => {
      setPermissionsFlag(true);
      render(() => <Agents {...agentsPageProps} />);
      const toggle = screen.getByRole('button', {
        name: 'Team default permissions',
      });
      expect(
        screen.queryByRole('region', { name: 'Team default permissions panel' })
      ).toBeNull();
      fireEvent.click(toggle);
      expect(
        screen.getByRole('region', { name: 'Team default permissions panel' })
          .textContent
      ).toContain('team-1');
      // One row open at a time.
      fireEvent.click(
        screen.getByRole('button', { name: "Macro's permissions" })
      );
      expect(
        screen.queryByRole('region', { name: 'Team default permissions panel' })
      ).toBeNull();
    });

    it('has no team default row without a team, the API or the flag', () => {
      agentMocks.currentTeam = null;
      setPermissionsFlag(true);
      const { unmount } = render(() => <Agents {...agentsPageProps} />);
      expect(
        screen.queryByRole('button', { name: 'Team default permissions' })
      ).toBeNull();
      unmount();
      agentMocks.currentTeam = { team: { id: 'team-1' } };
      permissionMocks.teamServed = false;
      render(() => <Agents {...agentsPageProps} />);
      expect(
        screen.queryByRole('button', { name: 'Team default permissions' })
      ).toBeNull();
    });

    it("saves a new agent's permissions once the agent exists", async () => {
      setPermissionsFlag(true);
      permissionMocks.applyDraft.mockResolvedValue(ok(undefined));
      render(() => <Agents {...agentsPageProps} />);
      fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
      const dialog = screen.getByRole('region', { name: 'New agent' });
      expect(
        within(dialog).getByRole('region', { name: 'New agent permissions' })
          .textContent
      ).toBe('Private');
      fireEvent.input(within(dialog).getByLabelText('Name'), {
        target: { value: 'Bug fixer' },
      });
      fireEvent.click(within(dialog).getByLabelText('Team'));
      // The section follows Who can use it.
      expect(
        within(dialog).getByRole('region', { name: 'New agent permissions' })
          .textContent
      ).toBe('Team');
      fireEvent.click(
        within(dialog).getByRole('button', { name: 'Create agent' })
      );
      await waitFor(() =>
        expect(permissionMocks.applyDraft).toHaveBeenCalledWith(
          'created-agent',
          {
            mode: 'own',
            sourcePolicyId: 'default-Team',
            changes: [],
          }
        )
      );
    });

    it("offers Retry when a new agent's permissions fail to save", async () => {
      setPermissionsFlag(true);
      permissionMocks.applyDraft.mockResolvedValue(err(new Error('refused')));
      render(() => <Agents {...agentsPageProps} />);
      fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
      const dialog = screen.getByRole('region', { name: 'New agent' });
      fireEvent.input(within(dialog).getByLabelText('Name'), {
        target: { value: 'Bug fixer' },
      });
      fireEvent.click(
        within(dialog).getByRole('button', { name: 'Create agent' })
      );
      await waitFor(() =>
        expect(agentMocks.toastFailure).toHaveBeenCalledWith(
          'Agent created, but its permissions weren’t saved',
          expect.objectContaining({
            actions: [expect.objectContaining({ label: 'Retry' })],
          })
        )
      );
      // The agent exists either way: the form closes.
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    });

    it('is not in the editor while the flag is off', () => {
      agentMocks.query.data = [ownAgent];
      render(() => <Agents {...agentsPageProps} />);
      fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));
      expect(panel('Bug fixer')).toBeNull();
    });

    it('holds a permissions link until the flag is on', () => {
      agentMocks.query.data = [ownAgent];
      requestAgentPermissions('agent-1');
      render(() => <Agents {...agentsPageProps} />);
      expect(panel('Bug fixer')).toBeNull();
      expect(agentSettingsRequest()).toBeDefined();

      setPermissionsFlag(true);
      expect(panel('Bug fixer')).toBeTruthy();
      expect(agentSettingsRequest()).toBeUndefined();
    });

    it("expands an agent's row when a link asks, at the linked group", () => {
      setPermissionsFlag(true);
      agentMocks.query.data = [ownAgent];
      requestAgentPermissions('agent-1', { group: 'email' });
      render(() => <Agents {...agentsPageProps} />);
      expect(panel('Bug fixer')?.textContent).toContain('at email');
      expect(
        screen
          .getByRole('button', { name: "Bug fixer's permissions" })
          .getAttribute('aria-expanded')
      ).toBe('true');
      expect(agentSettingsRequest()).toBeUndefined();
    });

    it("expands Macro's row for a link to the Macro persona", () => {
      setPermissionsFlag(true);
      requestAgentPermissions('00000000-0000-0000-0000-00000000a2a2');
      render(() => <Agents {...agentsPageProps} />);
      expect(panel('Macro')).toBeTruthy();
    });
  });

  it('lets team members edit without deleting or privatizing another creator agent', () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'team', team_id: 'team-1' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          description: 'Finds and fixes bugs.',
          created_by: 'macro|creator@example.com',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'all',
        channel_ids: [],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);

    expect(screen.getByRole('button', { name: 'Edit Bug fixer' })).toBeTruthy();
    expect(
      screen.queryByRole('button', { name: 'Delete Bug fixer' })
    ).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(within(dialog).getByLabelText('Team')).toHaveProperty(
      'checked',
      true
    );
    expect(within(dialog).getByLabelText('Private')).toHaveProperty(
      'disabled',
      true
    );
    expect(
      within(dialog).getByText('Only the agent creator can make it private.')
    ).toBeTruthy();
    expect(
      within(dialog).queryByRole('button', { name: 'Delete agent' })
    ).toBeNull();
  });

  it('lets the creator privatize and admins delete a team agent from its editor', async () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'team', team_id: 'team-1' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          description: 'Finds and fixes bugs.',
          created_by: 'macro|user@example.com',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'all',
        channel_ids: [],
      },
    ];

    const view = render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));
    expect(
      within(
        screen.getByRole('region', { name: /^(New|Edit) agent$/ })
      ).getByLabelText('Private')
    ).toHaveProperty('disabled', false);
    view.unmount();

    agentMocks.currentUserId = 'macro|team-owner@example.com';
    agentMocks.isTeamOwner = true;
    const ownerView = render(() => <Agents {...agentsPageProps} />);
    expect(
      screen.getByRole('button', { name: 'Delete Bug fixer' })
    ).toBeTruthy();
    ownerView.unmount();

    agentMocks.isTeamOwner = false;
    agentMocks.isTeamAdmin = true;
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));
    const editor = screen.getByRole('region', { name: 'Edit agent' });
    fireEvent.click(
      within(editor).getByRole('button', { name: 'Delete agent' })
    );
    expect(agentMocks.delete).not.toHaveBeenCalled();
    fireEvent.click(
      within(screen.getByRole('dialog')).getByRole('button', {
        name: 'Cancel',
      })
    );
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByRole('region', { name: 'Edit agent' })).toBeTruthy();

    fireEvent.click(
      within(editor).getByRole('button', { name: 'Delete agent' })
    );
    fireEvent.click(
      within(screen.getByRole('dialog')).getByRole('button', {
        name: 'Delete agent',
      })
    );
    await waitFor(() => {
      expect(agentMocks.delete).toHaveBeenCalledWith({
        agentId: 'agent-1',
        channelIds: [],
      });
      expect(screen.queryByRole('region', { name: 'Edit agent' })).toBeNull();
    });
  });

  it('confirms before deleting a created agent', async () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          description: 'Finds and fixes bugs.',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'selected',
        channel_ids: ['channel-engineering'],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Delete Bug fixer' }));

    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Delete Bug fixer?')).toBeTruthy();
    expect(agentMocks.delete).not.toHaveBeenCalled();

    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Delete agent' })
    );

    await waitFor(() => {
      expect(agentMocks.delete).toHaveBeenCalledWith({
        agentId: 'agent-1',
        channelIds: ['channel-engineering'],
      });
      expect(agentMocks.toastSuccess).toHaveBeenCalledWith('Agent deleted');
      expect(screen.queryByRole('dialog')).toBeNull();
    });
  });

  it('offers agent configuration without description and only connected harnesses', () => {
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(
      screen.getByText('Name it, tell it what to do, and pick where it runs.')
    ).toBeTruthy();

    expect(
      within(dialog).getByRole('button', { name: 'Upload avatar' })
    ).toBeTruthy();
    const avatarInput = dialog.querySelector(
      'input[type="file"]'
    ) as HTMLInputElement;
    fireEvent.change(avatarInput, {
      target: {
        files: [
          new File(['avatar'], 'agent-avatar.png', { type: 'image/png' }),
        ],
      },
    });
    expect(within(dialog).queryByText('agent-avatar.png')).toBeNull();
    expect(
      within(dialog).getByText('Optional · square images work best')
    ).toBeTruthy();
    expect(within(dialog).getByLabelText('Name')).toBeTruthy();
    expect(within(dialog).getByLabelText('@tag')).toBeTruthy();
    expect(within(dialog).queryByLabelText('Description')).toBeNull();
    expect(within(dialog).getByLabelText('Instructions')).toBeTruthy();
    expect(
      within(dialog).getByRole('radio', { name: 'In Macro' })
    ).toHaveProperty('checked', true);
    expect(
      within(dialog).getByRole('radio', { name: 'In Cursor' })
    ).toHaveProperty('disabled', true);
    expect(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    ).toHaveProperty('disabled', true);
    expect(within(dialog).queryByLabelText('Machine')).toBeNull();
    expect(within(dialog).getAllByLabelText('Default model')).toHaveLength(1);
    expect(within(dialog).getByText('Who can use it')).toBeTruthy();
    expect(within(dialog).getByRole('group', { name: 'Share' })).toBeTruthy();

    fireEvent.click(within(dialog).getByRole('button', { name: 'Show' }));
    expect(
      within(dialog).getByRole('group', { name: 'Channels' })
    ).toBeTruthy();
    fireEvent.click(within(dialog).getByLabelText('Specific channels'));
    const channelSearch =
      within(dialog).getByPlaceholderText('Search channels…');
    fireEvent.input(channelSearch, { target: { value: 'gen' } });
    expect(screen.getByRole('option', { name: 'general' })).toBeTruthy();
  });

  it('offers Connect Cursor instead of an unconnected Cursor option', () => {
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: 'New agent' });
    const cursor = within(dialog).getByRole('radio', { name: 'In Cursor' });
    expect(cursor).toHaveProperty('disabled', true);
    expect(
      within(dialog).getByRole('button', { name: 'Connect Cursor' })
    ).toBeTruthy();
    expect(
      within(dialog).getByRole('radio', { name: 'In Macro' })
    ).toHaveProperty('checked', true);
  });

  it('offers harness setup instead of an unpaired harness option', () => {
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: 'New agent' });
    const ownHarness = within(dialog).getByRole('radio', {
      name: 'On your machine',
    });
    expect(ownHarness).toHaveProperty('disabled', true);
    expect(
      within(dialog).getByRole('button', { name: 'Set up your own machine' })
    ).toBeTruthy();
    expect(within(dialog).queryByLabelText('Machine')).toBeNull();
  });

  it('keeps mention, permission, and channel choices collapsed under Advanced', () => {
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: 'New agent' });
    const toggle = within(dialog).getByRole('button', { name: 'Show' });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(
      within(dialog).getByText(
        'Chat agent · All channels · Your connected apps'
      )
    ).toBeTruthy();
    expect(within(dialog).queryByLabelText('Chat agent')).toBeNull();
    expect(
      within(dialog).queryByRole('group', { name: 'Channels' })
    ).toBeNull();

    fireEvent.click(toggle);
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(toggle.textContent).toBe('Hide');
    expect(
      within(dialog).getByRole('group', { name: 'Answering a mention' })
    ).toBeTruthy();
    expect(within(dialog).getByLabelText('Chat agent')).toHaveProperty(
      'checked',
      true
    );
    expect(
      within(dialog).getByRole('group', { name: 'Channels' })
    ).toBeTruthy();
    fireEvent.click(within(dialog).getByLabelText('Specific channels'));
    expect(
      within(dialog).getByText('Chat agent · 0 channels · Your connected apps')
    ).toBeTruthy();

    fireEvent.click(toggle);
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(within(dialog).queryByLabelText('Chat agent')).toBeNull();
  });

  it('explains why team sharing is disabled without a team', () => {
    agentMocks.currentTeam = null;

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    const teamOption = within(dialog).getByLabelText('Team');
    expect(teamOption).toHaveProperty('disabled', true);
    expect(
      teamOption.closest('label')?.classList.contains('cursor-not-allowed')
    ).toBe(true);
    // The choice's text and radio dim; trailing actions stay legible.
    expect(teamOption.classList.contains('opacity-50')).toBe(true);
    expect(
      within(dialog).getByText(
        'Team agents need a team owner. Create or join a team in Team settings to enable this option.'
      )
    ).toBeTruthy();
  });

  it('persists creation through the agents API', async () => {
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Bug fixer' },
    });
    fireEvent.input(within(dialog).getByLabelText('Instructions'), {
      target: { value: 'Fix the **root cause** and add tests.' },
    });
    fireEvent.click(within(dialog).getByLabelText('Team'));
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Create agent' })
    );

    await waitFor(() => {
      expect(agentMocks.create).toHaveBeenCalledWith({
        autoAcceptPermissions: true,
        avatarUrl: undefined,
        isCoding: false,
        channelIds: [],
        channelScope: 'all',
        defaultModel: Model.sonnet55,
        handle: 'bug-fixer',
        harness: 'in-memory',
        name: 'Bug fixer',
        instructions: 'Fix the **root cause** and add tests.',
        mcp: { scope: 'owner_connections' },
        teamId: 'team-1',
      });
      expect(agentMocks.toastSuccess).not.toHaveBeenCalled();
      expect(screen.queryByRole('dialog')).toBeNull();
    });
  });

  it("saves a new agent's API key after the agent, for its model's provider", async () => {
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Bug fixer' },
    });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Add key' }));
    fireEvent.input(within(dialog).getByLabelText('Anthropic API key'), {
      target: { value: 'sk-ant-api03-abc' },
    });
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Create agent' })
    );

    await waitFor(() => {
      expect(apiKeyMocks.save).toHaveBeenCalledWith(
        'created-agent',
        'sk-ant-api03-abc'
      );
      expect(screen.queryByRole('dialog')).toBeNull();
    });
  });

  it('offers an optional API key without asking for one', async () => {
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(within(dialog).queryByLabelText('Anthropic API key')).toBeNull();
    expect(
      within(dialog).getByText('Runs on Macro usage unless you add one.')
    ).toBeTruthy();

    fireEvent.click(within(dialog).getByRole('button', { name: 'Add key' }));
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Cancel API key' })
    );
    expect(within(dialog).queryByLabelText('Anthropic API key')).toBeNull();

    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Bug fixer' },
    });
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Create agent' })
    );
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
    expect(apiKeyMocks.save).not.toHaveBeenCalled();
    expect(apiKeyMocks.remove).not.toHaveBeenCalled();
  });

  it("removes an agent's saved API key, and locks the field on a free plan", async () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'all',
        channel_ids: [],
      },
    ];
    apiKeyMocks.query.data = {
      key: { provider: 'anthropic', updatedAt: '2026-10-20T12:00:00Z' },
      planAllows: true,
    };

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    const field = within(dialog).getByLabelText(
      'Anthropic API key'
    ) as HTMLInputElement;
    expect(field.placeholder).toBe('sk-ant-••••••••••••');

    fireEvent.click(within(dialog).getByRole('button', { name: 'Remove' }));
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Save changes' })
    );
    await waitFor(() => {
      expect(apiKeyMocks.remove).toHaveBeenCalledWith('agent-1');
    });
  });

  it('locks the API key field when the plan does not include agent keys', () => {
    apiKeyMocks.query.data = { key: null, planAllows: false };
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: Model.sonnet55,
        channel_scope: 'all',
        channel_ids: [],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });

    expect(within(dialog).queryByLabelText('Anthropic API key')).toBeNull();
    expect(
      within(dialog).queryByRole('button', { name: 'Add key' })
    ).toBeNull();
    expect(
      within(dialog).getByText(
        'Agent API keys are part of the Premium and Max plans.'
      )
    ).toBeTruthy();
  });

  it('offers Cursor and saves the model chosen from its dropdown', async () => {
    cursorMocks.status.data = {
      registered: true,
      updatedAt: '2026-08-27T12:00:00Z',
    };
    modelMocks.queries['cursor:'] = successfulModels([
      { id: 'cursor-small', name: 'Cursor Small' },
      { id: 'cursor-large', name: 'Cursor Large' },
    ]);

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    const cursor = within(dialog).getByRole('radio', { name: 'In Cursor' });
    expect(cursor).toHaveProperty('disabled', false);
    expect(
      within(dialog).queryByRole('button', { name: 'Connect Cursor' })
    ).toBeNull();
    expect(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    ).toHaveProperty('disabled', true);

    fireEvent.click(cursor);
    expect(cursor).toHaveProperty('checked', true);

    const defaultModel = within(dialog).getByLabelText('Default model');
    expect(modelOptions(defaultModel).getAllByRole('menuitem')).toHaveLength(2);
    expect(defaultModel.textContent).toBe('Cursor Small');
    chooseModelOption(defaultModel, 'Cursor Large');
    expect(defaultModel.textContent).toBe('Cursor Large');
    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Coding agent' },
    });
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Create agent' })
    );
    await waitFor(() =>
      expect(agentMocks.create).toHaveBeenCalledWith(
        expect.objectContaining({
          harness: 'cursor',
          defaultModel: 'cursor-large',
        })
      )
    );
  });

  it('opens the create form on a requested Macro computer', () => {
    const computer = {
      ...MACROD_HARNESS,
      id: 'computer-harness',
      name: 'Agent Box',
      computer_id: 'computer-1',
    };
    harnessMocks.query.data = [MACROD_HARNESS, computer];
    requestCreateAgent('computer-harness');

    render(() => <Agents {...agentsPageProps} />);

    const dialog = screen.getByRole('region', { name: 'New agent' });
    const where = within(dialog).getByTestId('computer-where-it-runs');
    expect(where.dataset.harnessId).toBe('computer-harness');
    expect(where.dataset.checked).toBe('true');
    expect(
      within(dialog).getByRole('radio', { name: 'In Macro' })
    ).toHaveProperty('checked', false);
    expect(agentSettingsRequest()).toBeUndefined();
  });

  it('offers registered macrod harnesses in the harness picker', () => {
    harnessMocks.query.data = [MACROD_HARNESS];

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(
      within(dialog).getByRole('radio', { name: 'In Macro' })
    ).toHaveProperty('checked', true);
    expect(
      within(dialog).getByRole('radio', { name: 'In Cursor' })
    ).toHaveProperty('disabled', true);
    const ownHarness = within(dialog).getByRole('radio', {
      name: 'On your machine',
    });
    expect(ownHarness).toHaveProperty('disabled', false);
    expect(
      within(dialog).queryByRole('button', { name: 'Set up your own machine' })
    ).toBeNull();

    fireEvent.click(ownHarness);
    const harness = within(dialog).getByLabelText('Machine');
    expect(harness).toHaveProperty('textContent', 'Dev box');
    expect(selectOptions(harness).getAllByRole('option')).toHaveLength(1);
    expect(
      selectOptions(harness).getByRole('option', { name: 'Dev box' })
    ).toBeTruthy();
  });

  it('preserves the selected harness and submission when the harness list refetches', async () => {
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const queryKey = ['refreshed-harnesses'];
    const fetchHarnesses = vi.fn(
      async (): Promise<Harness[]> => [{ ...MACROD_HARNESS }]
    );
    vi.mocked(useRunnableHarnessesQuery).mockImplementationOnce(() =>
      useQuery(() => ({
        queryKey,
        queryFn: fetchHarnesses,
        initialData: [MACROD_HARNESS],
      }))
    );
    modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels([
      { id: 'codex-model', name: 'Codex model' },
    ]);
    const view = render(() => (
      <QueryClientProvider client={client}>
        <Suspense>
          <Agents {...agentsPageProps} />
        </Suspense>
      </QueryClientProvider>
    ));
    await waitFor(() => expect(fetchHarnesses).toHaveBeenCalledOnce());
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.click(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    );
    const harness = within(dialog).getByLabelText('Machine');
    expect(
      selectOptions(harness).getByRole('option', { name: 'Dev box' })
    ).toBeTruthy();
    chooseSelectOption(harness, 'Dev box');
    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Coding agent' },
    });

    for (let refresh = 0; refresh < 2; refresh++) {
      await client.refetchQueries({ queryKey });
      expect(harness).toHaveProperty('textContent', 'Dev box');
      expect(within(dialog).getByLabelText('Default model')).toHaveProperty(
        'textContent',
        'Codex model'
      );
    }
    expect(fetchHarnesses).toHaveBeenCalledTimes(3);
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Create agent' })
    );
    await waitFor(() =>
      expect(agentMocks.create).toHaveBeenCalledWith(
        expect.objectContaining({
          harness: 'macrod',
          harnessId: MACROD_HARNESS.id,
          defaultModel: 'codex-model',
        })
      )
    );
    view.unmount();
    client.clear();
  });

  it('keeps loading, error, and unsupported states independent per harness', () => {
    cursorMocks.status.data = {
      registered: true,
      updatedAt: '2026-08-27T12:00:00Z',
    };
    const loadingHarness = {
      ...MACROD_HARNESS,
      id: '4f1c9d2e-8a4b-4c5d-9e6f-1a2b3c4d5e70',
      name: 'Loading box',
    };
    harnessMocks.query.data = [MACROD_HARNESS, loadingHarness];
    const retry = vi.fn();
    modelMocks.queries['cursor:'] = {
      isPending: false,
      isError: true,
      isSuccess: false,
      refetch: retry,
    };
    modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = {
      data: { status: 'unsupported', models: [] },
      isPending: false,
      isError: false,
      isSuccess: true,
      refetch: vi.fn(),
    };
    modelMocks.queries[`macrod:${loadingHarness.id}`] = {
      isPending: true,
      isError: false,
      isSuccess: false,
      refetch: vi.fn(),
    };

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(within(dialog).getByText('Sonnet 5.5')).toBeTruthy();

    fireEvent.click(within(dialog).getByRole('radio', { name: 'In Cursor' }));
    expect(
      within(dialog).getByText(/Could not load models for Cursor/)
    ).toBeTruthy();
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Retry models for Cursor' })
    );
    expect(retry).toHaveBeenCalledOnce();

    // The first paired harness is picked when the option is chosen.
    fireEvent.click(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    );
    const harness = within(dialog).getByLabelText('Machine');
    expect(harness).toHaveProperty('textContent', 'Dev box');
    expect(
      within(dialog).getByText(
        'Model selection is unsupported by this machine.'
      )
    ).toBeTruthy();

    chooseSelectOption(harness, 'Loading box');
    expect(within(dialog).getByText('Loading models…')).toBeTruthy();
  });

  it('uses the discovered model selector for macrod harnesses', () => {
    harnessMocks.query.data = [MACROD_HARNESS];
    modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels(
      [
        { id: 'claude-code', name: 'Claude Code' },
        { id: 'codex', name: 'Codex' },
      ],
      'codex'
    );

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.click(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    );

    const defaultModel = within(dialog).getByLabelText('Default model');
    expect(defaultModel.tagName).toBe('BUTTON');
    expect(defaultModel).toHaveProperty('textContent', 'Codex');
    expect(modelOptions(defaultModel).getAllByRole('menuitem')).toHaveLength(2);
  });

  it('falls back to the first advertised model when current is absent', () => {
    harnessMocks.query.data = [MACROD_HARNESS];
    modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels(
      [
        { id: 'claude-code', name: 'Claude Code' },
        { id: 'codex', name: 'Codex' },
      ],
      'retired-model'
    );

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.click(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    );

    expect(within(dialog).getByLabelText('Default model')).toHaveProperty(
      'textContent',
      'Claude Code'
    );
  });

  it('shows the current model when an available catalog has no options', () => {
    harnessMocks.query.data = [MACROD_HARNESS];
    modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels(
      [],
      'provider-default'
    );

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.click(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    );

    const defaultModel = within(dialog).getByLabelText('Default model');
    expect(defaultModel).toHaveProperty(
      'textContent',
      'provider-default (unavailable)'
    );
    expect(
      modelOptions(defaultModel).getByRole('menuitem', {
        name: 'provider-default (unavailable)',
      })
    ).toBeTruthy();
  });

  it('submits macrod agents with the macrod slug and harness id', async () => {
    harnessMocks.query.data = [MACROD_HARNESS];
    modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels(
      [{ id: 'claude-code', name: 'Claude Code' }],
      'claude-code'
    );

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Bug fixer' },
    });
    fireEvent.click(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    );
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Create agent' })
    );

    await waitFor(() => {
      expect(agentMocks.create).toHaveBeenCalledWith({
        autoAcceptPermissions: false,
        avatarUrl: undefined,
        isCoding: true,
        channelIds: [],
        channelScope: 'all',
        defaultModel: 'claude-code',
        handle: 'bug-fixer',
        harness: 'macrod',
        harnessId: MACROD_HARNESS.id,
        name: 'Bug fixer',
        instructions: '',
        mcp: { scope: 'owner_connections' },
        teamId: undefined,
      });
    });
  });

  it('seeds the coding choice from the runtime and lets the user override it', async () => {
    harnessMocks.query.data = [MACROD_HARNESS];
    modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels(
      [{ id: 'claude-code', name: 'Claude Code' }],
      'claude-code'
    );

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Chatty' },
    });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Show' }));
    // Macro's in-memory runtime chats; a macrod harness codes.
    expect(within(dialog).getByLabelText('Chat agent')).toHaveProperty(
      'checked',
      true
    );
    fireEvent.click(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    );
    expect(within(dialog).getByLabelText('Coding agent')).toHaveProperty(
      'checked',
      true
    );
    fireEvent.click(within(dialog).getByLabelText('Chat agent'));
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Create agent' })
    );

    await waitFor(() => {
      expect(agentMocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ harness: 'macrod', isCoding: false })
      );
    });
  });

  it('preserves and labels a saved model missing from the fresh catalog', () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: 'retired-model',
        channel_scope: 'all',
        channel_ids: [],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));

    const defaultModel = within(
      screen.getByRole('region', { name: /^(New|Edit) agent$/ })
    ).getByLabelText('Default model');
    expect(defaultModel).toHaveProperty(
      'textContent',
      'retired-model (saved, unavailable)'
    );
    fireEvent.keyDown(defaultModel, { key: 'Enter' });
    fireEvent.input(screen.getByRole('textbox', { name: 'Search models' }), {
      target: { value: 'retired' },
    });
    expect(
      screen.getByRole('menuitem', {
        name: /^retired-model \(saved, unavailable\)/,
      })
    ).toBeTruthy();
  });

  it('shows and saves a Macro agent on a retired model as its replacement', async () => {
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'in-memory',
        default_model: 'anthropic/claude-haiku-4-5',
        channel_scope: 'all',
        channel_ids: [],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);
    const list = screen.getByRole('region', { name: 'Your agents' });
    expect(
      within(list).getByText('In Macro · Haiku 5.5 · All channels')
    ).toBeTruthy();

    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(within(dialog).getByLabelText('Default model')).toHaveProperty(
      'textContent',
      'Haiku 5.5'
    );
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Save changes' })
    );

    await waitFor(() =>
      expect(agentMocks.update).toHaveBeenCalledWith(
        expect.objectContaining({ defaultModel: Model.haiku55 })
      )
    );
  });

  it('preselects the bound macrod harness when editing', () => {
    harnessMocks.query.data = [MACROD_HARNESS];
    modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels([
      { id: 'default', name: 'Harness default' },
    ]);
    agentMocks.query.data = [
      {
        bot: {
          id: 'agent-1',
          kind: 'owned',
          owner: { type: 'user', user_id: 'macro|user@example.com' },
          name: 'Bug fixer',
          handle: 'bug-fixer',
          description: 'Finds and fixes bugs.',
          has_agent: true,
          created_at: '2026-08-27T12:00:00Z',
          updated_at: '2026-08-27T12:00:00Z',
        },
        instructions: 'Fix the root cause.',
        harness: 'macrod',
        harness_id: MACROD_HARNESS.id,
        default_model: 'default',
        channel_scope: 'all',
        channel_ids: [],
      },
    ];

    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Bug fixer' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(
      within(dialog).getByRole('radio', { name: 'On your machine' })
    ).toHaveProperty('checked', true);
    expect(within(dialog).getByLabelText('Machine')).toHaveProperty(
      'textContent',
      'Dev box'
    );
    const defaultModel = within(dialog).getByLabelText('Default model');
    expect(defaultModel.tagName).toBe('BUTTON');
    expect(defaultModel).toHaveProperty('textContent', 'Harness default');
  });

  const linearAgent = {
    bot: {
      id: 'agent-mcp',
      kind: 'owned',
      owner: { type: 'team', team_id: 'team-1' },
      name: 'Triage bot',
      handle: 'triage-bot',
      has_agent: true,
      created_by: 'macro|user@example.com',
      created_at: '2026-08-27T12:00:00Z',
      updated_at: '2026-08-27T12:00:00Z',
    },
    instructions: '',
    harness: 'in-memory',
    default_model: Model.sonnet55,
    channel_scope: 'all',
    channel_ids: [],
    mcp: {
      scope: 'selected',
      servers: [
        { app_slug: 'linear', server_name: 'Linear' },
        { app_slug: 'notion', server_name: 'Notion' },
      ],
    },
  };

  it('defaults new agents to the owner connections policy', () => {
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(
      within(dialog).getByText(
        'Chat agent · All channels · Your connected apps'
      )
    ).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Show' }));
    expect(
      within(dialog).getByLabelText('Use my connected apps')
    ).toHaveProperty('checked', true);
    expect(within(dialog).queryByLabelText('Search connectors')).toBeNull();
  });

  it('picks apps from the whole catalog, shows the viewer connection state, and persists them', async () => {
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Triage bot' },
    });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Show' }));
    fireEvent.click(within(dialog).getByLabelText('Specific apps'));

    // An explicit selection with nothing in it is not something to save.
    expect(
      within(dialog).getByRole('button', { name: 'Create agent' })
    ).toHaveProperty('disabled', true);

    within(dialog).getByLabelText('Search connectors').focus();
    fireEvent.input(within(dialog).getByLabelText('Search connectors'), {
      target: { value: 'lin' },
    });
    await waitFor(() => {
      expect(screen.getByRole('option', { name: /Linear/ })).toBeTruthy();
    });
    fireEvent.click(screen.getByRole('option', { name: /Linear/ }));

    // The pick is listed as not connected for this viewer, with a way in.
    await waitFor(() => {
      expect(within(dialog).getByText('Linear')).toBeTruthy();
    });
    expect(within(dialog).getByLabelText('Not connected')).toBeTruthy();
    expect(
      within(dialog).getByRole('button', { name: 'Connect' })
    ).toBeTruthy();
    // ...and no longer offered by the search.
    fireEvent.input(within(dialog).getByLabelText('Search connectors'), {
      target: { value: 'lin' },
    });
    await waitFor(() => {
      expect(screen.queryByRole('option', { name: /Linear/ })).toBeNull();
    });

    // Unconnected picks never block saving: the agent's author chooses the
    // apps, each person connects their own.
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Create agent' })
    );
    await waitFor(() => {
      expect(agentMocks.create).toHaveBeenCalledWith(
        expect.objectContaining({
          mcp: {
            scope: 'selected',
            servers: [{ app_slug: 'linear', server_name: 'Linear' }],
          },
        })
      );
    });
  });

  it('connects a picked app in place and flips its indicator without saving', async () => {
    agentMocks.update.mockClear();
    agentMocks.query.data = [linearAgent];
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Edit Triage bot' }));

    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    expect(
      within(dialog).getByText('Chat agent · All channels · 2 selected apps')
    ).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Show' }));
    expect(within(dialog).getByLabelText('Specific apps')).toHaveProperty(
      'checked',
      true
    );
    expect(within(dialog).getAllByLabelText('Not connected')).toHaveLength(2);
    // Team agents say out loud that connections are per person.
    expect(within(dialog).getByText(/Connections are personal/)).toBeTruthy();

    // Linear is listed first; its row carries the first Connect action.
    fireEvent.click(
      within(dialog).getAllByRole('button', {
        name: 'Connect',
      })[0] as HTMLElement
    );

    await waitFor(() => {
      expect(connectorMocks.connect).toHaveBeenCalledWith(
        expect.objectContaining({ key: 'app/linear' })
      );
    });
    expect(agentMocks.update).not.toHaveBeenCalled();

    // Removing one pick keeps the other.
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Remove Notion' })
    );
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Save changes' })
    );
    await waitFor(() => {
      expect(agentMocks.update).toHaveBeenCalledWith(
        expect.objectContaining({
          mcp: {
            scope: 'selected',
            servers: [{ app_slug: 'linear', server_name: 'Linear' }],
          },
        })
      );
    });
  });
});

it('requires prompts unless the harness operator permits bypass', async () => {
  harnessMocks.query.data = [MACROD_HARNESS];
  modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels([
    { id: 'claude-code', name: 'Claude Code' },
  ]);
  render(() => <Agents {...agentsPageProps} />);
  fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
  const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
  fireEvent.click(
    within(dialog).getByRole('radio', { name: 'On your machine' })
  );
  fireEvent.click(within(dialog).getByRole('button', { name: 'Show' }));
  expect(within(dialog).getByLabelText('Always prompt')).toHaveProperty(
    'checked',
    true
  );
  expect(within(dialog).queryByLabelText('Always bypass')).toBeNull();
});

it('offers bypass only after harness consent and resets the choice on harness change', async () => {
  harnessMocks.query.data = [
    { ...MACROD_HARNESS, allow_permission_bypass: true },
    { ...MACROD_HARNESS, id: 'prompt-only', name: 'Prompt only' },
  ];
  modelMocks.queries[`macrod:${MACROD_HARNESS.id}`] = successfulModels([
    { id: 'claude-code', name: 'Claude Code' },
  ]);
  render(() => <Agents {...agentsPageProps} />);
  fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
  const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
  fireEvent.click(
    within(dialog).getByRole('radio', { name: 'On your machine' })
  );
  fireEvent.click(within(dialog).getByRole('button', { name: 'Show' }));
  expect(within(dialog).getByLabelText('Always prompt')).toHaveProperty(
    'checked',
    true
  );
  fireEvent.click(within(dialog).getByLabelText('Always bypass'));
  expect(within(dialog).getByLabelText('Always bypass')).toHaveProperty(
    'checked',
    true
  );
  chooseSelectOption(within(dialog).getByLabelText('Machine'), 'Prompt only');
  expect(within(dialog).getByLabelText('Always prompt')).toHaveProperty(
    'checked',
    true
  );
  expect(within(dialog).queryByLabelText('Always bypass')).toBeNull();
});

it.each(['in-memory', 'cursor'])(
  'hides permission choices and saves bypass for built-in %s',
  async (harness) => {
    cursorMocks.status.data.registered = true;
    modelMocks.queries[`${harness}:`] = successfulModels([
      { id: 'provider-default', name: 'Provider default' },
    ]);
    agentMocks.create.mockClear();
    render(() => <Agents {...agentsPageProps} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add agent' }));
    const dialog = screen.getByRole('region', { name: /^(New|Edit) agent$/ });
    fireEvent.input(within(dialog).getByLabelText('Name'), {
      target: { value: 'Built-in agent' },
    });
    fireEvent.click(
      within(dialog).getByRole('radio', {
        name: {
          'in-memory': 'In Macro',
          cursor: 'In Cursor',
        }[harness]!,
      })
    );
    fireEvent.click(within(dialog).getByRole('button', { name: 'Show' }));
    expect(within(dialog).getByLabelText('Chat agent')).toBeTruthy();
    expect(within(dialog).queryByText('Permission requests')).toBeNull();
    expect(within(dialog).queryByLabelText('Always prompt')).toBeNull();
    expect(within(dialog).queryByLabelText('Always bypass')).toBeNull();
    fireEvent.click(
      within(dialog).getByRole('button', { name: 'Create agent' })
    );
    await waitFor(() => {
      expect(agentMocks.create).toHaveBeenCalledWith(
        expect.objectContaining({ harness, autoAcceptPermissions: true })
      );
    });
  }
);
