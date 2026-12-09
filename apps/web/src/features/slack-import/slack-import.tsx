import { hideImportPromotion } from '@app/features/connector-import/primitives/promotion';
import { SettingsSurface } from '@app/features/settings/primitives';
import { requestConnectApp } from '@core/connectors/pendingConnect';
import { useSettingsState } from '@core/constant/SettingsState';
import { useChannelDirectory } from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { holdAutomaticReload } from '@core/util/reloadForNewerBuild';
import { refreshChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { revalidateChannelLists } from '@queries/soup/graphql/channel-list-revalidation';
import { invalidateAllSoup } from '@queries/soup/normalized-cache';
import { createConnectionWebsocketEffect } from '@service-connection/websocket';
// ast-grep-ignore: tsx-no-service-client-outside-queries -- Composition only; endpoint calls remain in the query adapter.
import { storageServiceClient } from '@service-storage/client';
import {
  channelListPushesAvailable,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { uploadSlackImport } from '@service-storage/slack-import-upload';
import { Skeleton } from '@ui/components/Skeleton';
import { type JSX, Show, Suspense } from 'solid-js';
import type { ImportJob } from './context/contracts';
import { ImportProvider } from './context/import-context';
import {
  createArchiveSource,
  protectImportFile,
} from './queries/archive-source';
import { createImportSource } from './queries/import-source';
import { ImportDialog, type ImportDialogTrigger } from './views/import-dialog';

type Props = {
  teamId: string;
  isAdmin: boolean;
  trigger?: ImportDialogTrigger;
  /** Open straight to the archive upload; the host offers channel picking. */
  historyOnly?: boolean;
};

export function SlackImport(props: Props): JSX.Element {
  return (
    <Show when={props.isAdmin}>
      <Show when={props.teamId} keyed>
        {(teamId) => (
          <Suspense
            fallback={
              // A host-supplied trigger lives elsewhere (the Chat rail card);
              // only the Settings row has a loading placeholder.
              props.trigger ? null : (
                <SettingsSurface>
                  <Skeleton.Root
                    label="Loading Slack import"
                    class="flex items-center gap-3 p-3"
                  >
                    <Skeleton.Box radius="md" class="size-8" />
                    <span class="flex min-w-0 flex-1 flex-col">
                      <Skeleton.Line size="sm" width={96} />
                      <Skeleton.Line size="xs" width={200} />
                    </span>
                    <Skeleton.Box radius="full" class="h-8 w-20" />
                  </Skeleton.Root>
                </SettingsSurface>
              )
            }
          >
            <SlackImportSettings
              teamId={teamId}
              trigger={props.trigger}
              historyOnly={props.historyOnly}
            />
          </Suspense>
        )}
      </Show>
    </Show>
  );
}

function SlackImportSettings(props: {
  teamId: string;
  trigger?: ImportDialogTrigger;
  historyOnly?: boolean;
}): JSX.Element {
  const directory = useChannelDirectory();
  const userId = useUserId();
  const client = getGraphqlSoupClient();
  const { openSettings } = useSettingsState();
  const connectSlack = () => {
    requestConnectApp('slack', { intent: 'import-slack-channels' });
    openSettings('Connected');
  };
  function channelHref(id: string): string | undefined {
    if (directory.lookup(id).status !== 'loaded') return undefined;
    return `/app/channel/${encodeURIComponent(id)}`;
  }
  async function onCompleted(job: ImportJob): Promise<void> {
    if (
      job.status === 'completed' ||
      (job.status === 'completed_with_errors' &&
        job.conversations.some(
          (conversation) => conversation.status === 'completed'
        ))
    ) {
      hideImportPromotion(userId(), 'channels');
    }
    const importedRowsQueued =
      channelListPushesAvailable(client) &&
      job.status === 'completed' &&
      job.conversations.length > 0 &&
      job.conversations.every(
        (conversation) => conversation.channelUpdatesQueued
      );
    invalidateAllSoup();
    await Promise.all([
      refreshChannelDirectory(),
      revalidateChannelLists(client, { importedRowsQueued }),
    ]);
  }
  return (
    <ImportProvider
      context={{
        createSource: (inputs) =>
          createImportSource(
            {
              client: storageServiceClient,
              queryClient,
              gatewayEffect: createConnectionWebsocketEffect,
              upload: uploadSlackImport,
            },
            inputs
          ),
        createArchive: createArchiveSource,
        protectFile: () => protectImportFile(holdAutomaticReload),
        newToken: () => crypto.randomUUID(),
      }}
    >
      <ImportDialog
        teamId={props.teamId}
        trigger={props.trigger}
        onConnect={props.historyOnly ? undefined : connectSlack}
        onCompleted={onCompleted}
        channelHref={channelHref}
      />
    </ImportProvider>
  );
}
