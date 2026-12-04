import '@app/index.css';
import { TagSetsProvider } from '@app/features/property/tags/tag-sets-context';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { UserContextProvider } from '@core/context/user';
import { EntityProvider } from '@entity';
import { staticChannelDirectory } from '@queries/channel/directory';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { onMount } from 'solid-js';
import { render } from 'solid-js/web';
import {
  GlobalBulkEditEntityModal,
  openBulkEditModal,
} from '../bulk-edit/BulkEditEntityModal';
import type { DocumentEntity, TaskEntity } from '../types/entity';

const task: TaskEntity = {
  id: '01a23e68-0000-7000-8000-000000000001',
  type: 'document',
  name: 'Plan the offsite',
  ownerId: 'macro|viewer@example.com',
  fileType: 'md',
  subType: { type: 'task' },
};

const notes: DocumentEntity = {
  id: '01a23e68-0000-7000-8000-000000000002',
  type: 'document',
  name: 'Offsite notes',
  ownerId: 'macro|viewer@example.com',
  fileType: 'md',
};

const queryClient = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});

/** The Delete confirmation for a task and a document, as a row menu,
 * File actions or the command menu opens it. */
function Fixture() {
  onMount(() => openBulkEditModal({ view: 'delete', entities: [task, notes] }));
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
                <QuickAccessProvider>
                  <EmailLinksContextProvider>
                    <MobileSettingsProvider>
                      <TagSetsProvider tagSets={() => []}>
                        <Fixture />
                      </TagSetsProvider>
                    </MobileSettingsProvider>
                  </EmailLinksContextProvider>
                </QuickAccessProvider>
              </ChannelDirectoryProvider>
            </UserContextProvider>
          </EntityProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  document.getElementById('root')!
);
