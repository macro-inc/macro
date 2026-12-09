import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ImportJob } from './context/contracts';
import { importReceipt } from './tests/fake-sources';

const host = vi.hoisted(() => ({
  enabled: true,
  receivesChannelPushes: true,
  directory: vi.fn(() => ({
    lookup: (id: string) => ({
      status: host.loaded.includes(id) ? 'loaded' : 'missing',
    }),
  })),
  loaded: [] as string[],
  refreshDirectory: vi.fn(async () => {}),
  invalidateSoup: vi.fn(),
  revalidate: vi.fn(async () => {}),
  createSource: vi.fn(),
  view: vi.fn(),
  openSettings: vi.fn(),
  requestConnect: vi.fn(),
  hidePromotion: vi.fn(),
  props: undefined as
    | {
        onCompleted(job: ImportJob): Promise<void>;
        channelHref(id: string): string | undefined;
        onConnect?: () => void;
      }
    | undefined,
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: host.enabled }),
}));
vi.mock('@core/constant/featureFlags', () => ({}));
vi.mock('@core/constant/SettingsState', () => ({
  useSettingsState: () => ({ openSettings: host.openSettings }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'me' }));
vi.mock('@app/features/connector-import/primitives/promotion', () => ({
  hideImportPromotion: host.hidePromotion,
}));
vi.mock('@core/connectors/pendingConnect', () => ({
  requestConnectApp: host.requestConnect,
}));
vi.mock('@core/util/reloadForNewerBuild', () => ({
  holdAutomaticReload: vi.fn(),
}));
vi.mock('@core/context/channels', () => ({
  useChannelDirectory: host.directory,
}));
vi.mock('@queries/channel/directory', () => ({
  refreshChannelDirectory: host.refreshDirectory,
}));
vi.mock('@queries/client', () => ({ queryClient: {} }));
vi.mock('@queries/soup/graphql/channel-list-revalidation', () => ({
  revalidateChannelLists: host.revalidate,
}));
vi.mock('@queries/soup/normalized-cache', () => ({
  invalidateAllSoup: host.invalidateSoup,
}));
vi.mock('@service-connection/websocket', () => ({
  createConnectionWebsocketEffect: vi.fn(),
}));
vi.mock('@service-storage/client', () => ({ storageServiceClient: {} }));
vi.mock('@service-storage/graphql-soup', () => ({
  channelListPushesAvailable: () => host.receivesChannelPushes,
  getGraphqlSoupClient: () => ({}),
}));
vi.mock('@service-storage/slack-import-upload', () => ({
  uploadSlackImport: vi.fn(),
}));
vi.mock('./queries/import-source', () => ({
  createImportSource: host.createSource,
}));
vi.mock('./queries/archive-source', () => ({
  createArchiveSource: vi.fn(),
  protectImportFile: vi.fn(),
}));
vi.mock('./views/import-dialog', async () => {
  const { useImportContext } = await import('./context/import-context');
  return {
    ImportDialog: (
      props: NonNullable<typeof host.props> & { teamId: string }
    ) => {
      host.view(props.teamId);
      host.props = props;
      useImportContext().createSource({
        teamId: () => props.teamId,
        jobId: () => undefined,
        enabled: () => true,
      });
      return <p>Mounted import</p>;
    },
  };
});

import { SlackImport } from './slack-import';

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  host.enabled = true;
  host.receivesChannelPushes = true;
  host.loaded = [];
});

describe('Slack import production boundary', () => {
  it('hands off to the existing Slack connector flow', async () => {
    render(() => <SlackImport teamId="team" isAdmin />);
    await screen.findByText('Mounted import');
    host.props!.onConnect!();
    expect(host.requestConnect).toHaveBeenCalledWith('slack', {
      intent: 'import-slack-channels',
    });
    expect(host.openSettings).toHaveBeenCalledWith('Connected');
  });

  it.each([{ isAdmin: false, enabled: true }])(
    'mounts no queries for $isAdmin admin / $enabled flag',
    (gate) => {
      host.enabled = gate.enabled;
      render(() => <SlackImport teamId="team" isAdmin={gate.isAdmin} />);
      expect(screen.queryByText('Mounted import')).toBeNull();
      expect(host.directory).not.toHaveBeenCalled();
      expect(host.createSource).not.toHaveBeenCalled();
    }
  );

  it('remounts on team changes, unmounts on role revocation and wires all completion refreshes', async () => {
    const [admin, setAdmin] = createSignal(true);
    const [teamId, setTeamId] = createSignal('one');
    render(() => <SlackImport teamId={teamId()} isAdmin={admin()} />);
    await screen.findByText('Mounted import');
    expect(host.createSource).toHaveBeenCalledOnce();
    await host.props!.onCompleted(importReceipt());
    expect(host.refreshDirectory).toHaveBeenCalledOnce();
    expect(host.invalidateSoup).toHaveBeenCalledOnce();
    expect(host.revalidate).toHaveBeenCalledOnce();
    expect(host.props!.channelHref(importReceipt().jobId)).toBeUndefined();
    host.loaded = ['imported'];
    expect(host.props!.channelHref('imported')).toBe('/app/channel/imported');
    setTeamId('two');
    await waitFor(() => expect(host.view).toHaveBeenLastCalledWith('two'));
    setAdmin(false);
    expect(screen.queryByText('Mounted import')).toBeNull();
  });

  it.each(['failed', 'cancelled', 'completed_with_errors'] as const)(
    'does not hide the promotion for %s imports without successful channels',
    async (status) => {
      render(() => <SlackImport teamId="team" isAdmin />);
      await screen.findByText('Mounted import');
      await host.props!.onCompleted(importReceipt({ status }));
      expect(host.hidePromotion).not.toHaveBeenCalled();
    }
  );

  it('narrows completion refreshes when each channel update is queued', async () => {
    render(() => <SlackImport teamId="team" isAdmin />);
    await screen.findByText('Mounted import');
    const job = importReceipt({ status: 'completed' });
    await host.props!.onCompleted(job);
    expect(host.revalidate).toHaveBeenLastCalledWith(expect.anything(), {
      importedRowsQueued: false,
    });
    const queued = {
      ...job,
      conversations: job.conversations.map((conversation) => ({
        ...conversation,
        channelUpdatesQueued: true,
      })),
    };
    await host.props!.onCompleted(queued);
    expect(host.revalidate).toHaveBeenLastCalledWith(expect.anything(), {
      importedRowsQueued: true,
    });
    host.receivesChannelPushes = false;
    await host.props!.onCompleted(queued);
    expect(host.revalidate).toHaveBeenLastCalledWith(expect.anything(), {
      importedRowsQueued: false,
    });
  });

  it('hides the promotion after successful completion even if refreshing fails', async () => {
    render(() => <SlackImport teamId="team" isAdmin />);
    await screen.findByText('Mounted import');
    host.refreshDirectory.mockRejectedValueOnce(new Error('Refresh failed'));
    await expect(
      host.props!.onCompleted(importReceipt({ status: 'completed' }))
    ).rejects.toThrow('Refresh failed');
    expect(host.hidePromotion).toHaveBeenCalledWith('me', 'channels');
  });

  it('hides after a partial import with a completed channel', async () => {
    render(() => <SlackImport teamId="team" isAdmin />);
    await screen.findByText('Mounted import');
    const job = importReceipt({ status: 'completed_with_errors' });
    await host.props!.onCompleted({
      ...job,
      conversations: [{ ...job.conversations[0], status: 'completed' }],
    });
    expect(host.hidePromotion).toHaveBeenCalledWith('me', 'channels');
  });
});
