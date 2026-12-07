import '@fontsource-variable/inter';
import '@app/index.css';
import {
  GlobalBulkEditEntityModal,
  openBulkEditModal,
} from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import type { EntityData } from '@app/features/entity/types/entity';
import { TagSetsProvider } from '@app/features/property/tags/tag-sets-context';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { EntityProvider } from '@entity';
import { authKeys } from '@queries/auth/keys';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { createFolderList } from '@queries/storage/folder-list';
import { QueryClientProvider } from '@tanstack/solid-query';
import { onMount } from 'solid-js';
import { render } from 'solid-js/web';

declare global {
  interface Window {
    /** What the modal reported when it closed. */
    moveOutcome?:
      | {
          kind: 'moved';
          folder: {
            id: string | null;
            name: string;
            count: number;
            afterClose: boolean;
          };
        }
      | { kind: 'failed' }
      | { kind: 'cancelled' };
  }
}

const VIEWER = 'macro|viewer@example.com';
// The folder ids the e2e's stubbed folder list uses.
const Q4_LAUNCH = '01a23e68-0000-7000-8000-00000000f003';
const PROJECTS = '01a23e68-0000-7000-8000-00000000f001';

const params = new URLSearchParams(location.search);
document.documentElement.dataset.touchDevice = String(isTouchDevice());
applyTheme(params.has('light') ? 'Macro Light' : 'Macro Dark');
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER,
  authenticated: true,
});

/** `?folder` moves the Projects folder itself; otherwise two documents that
 * sit in Q4 launch. */
const entities: EntityData[] = params.has('folder')
  ? [
      // At My Drive's root, said as Soup's rows say it.
      {
        id: PROJECTS,
        type: 'project',
        name: 'Projects',
        ownerId: VIEWER,
        projectId: undefined,
      },
    ]
  : [
      {
        id: '01a23e68-0000-7000-8000-000000000001',
        type: 'document',
        name: 'Launch checklist',
        ownerId: VIEWER,
        fileType: 'md',
        projectId: Q4_LAUNCH,
      },
      {
        id: '01a23e68-0000-7000-8000-000000000002',
        type: 'document',
        name: 'Press kit',
        ownerId: VIEWER,
        fileType: 'md',
        projectId: Q4_LAUNCH,
      },
    ];

/** Move to folder for a selection, as a row menu, File actions or the
 * command menu opens it. */
function Fixture() {
  // The app keeps a folder list mounted beside the modal, as Drive's sidebar
  // does, so a create still reads it again after the modal closes.
  createFolderList();
  onMount(() =>
    openBulkEditModal({
      view: 'moveToProject',
      entities,
      onMoved: (folder) => {
        window.moveOutcome = { kind: 'moved', folder };
      },
      onError: () => {
        window.moveOutcome = { kind: 'failed' };
      },
      onCancel: () => {
        window.moveOutcome = { kind: 'cancelled' };
      },
    })
  );
  return <GlobalBulkEditEntityModal />;
}

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <EntityProvider>
            <UserContextProvider>
              <ChannelDirectoryProvider
                directory={staticChannelDirectory(() => [])}
              >
                {/* Signed in, Quick Access reads email links, as in Root. */}
                <EmailLinksContextProvider>
                  <QuickAccessProvider>
                    <MobileSettingsProvider>
                      <TagSetsProvider tagSets={() => []}>
                        <Fixture />
                      </TagSetsProvider>
                    </MobileSettingsProvider>
                  </QuickAccessProvider>
                </EmailLinksContextProvider>
              </ChannelDirectoryProvider>
            </UserContextProvider>
          </EntityProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  document.getElementById('root')!
);
