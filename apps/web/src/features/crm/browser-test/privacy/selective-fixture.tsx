import '@fontsource-variable/inter';
import { ViewShell } from '@app/components/view-shell';
import { SettingsSearchTarget } from '@app/features/settings/components/settings-search-target';
import { SettingsSidebar } from '@app/features/settings/components/settings-sidebar';
import {
  type SettingsSearchResult,
  searchSettings,
} from '@app/features/settings/core/settings-search';
import { MobileSettingsSheet } from '@app/features/settings/MobileSettingsSheet';
import { SettingsPage } from '@app/features/settings/primitives';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import type { SettingsTab } from '@core/constant/SettingsState';
import { SETTINGS_TAB_GROUPS } from '@core/constant/settingsTabsConfig';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { queryClient, queryPersistence } from '@queries/client';
import { crmProtectedQueryKey } from '@queries/crm-cache-scope';
import { previewKeys } from '@queries/preview/keys';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, Show, Suspense } from 'solid-js';
import {
  MailboxRemovalSettings,
  TrashRemovalSettings,
} from '../../mailbox-removal-settings';
import { CrmEmailPrivacySettings } from '../../views/email-privacy';
import { EmailSyncSection } from '../../views/email-sync-settings';
import { finishPolicyRead, policyCalls } from './policy-adapter';
import { finishPrivacyRead, lastChange, lastToast } from './preview-adapters';
import {
  failReads,
  releaseCount,
  releaseRestore,
  removalCalls,
} from './removal-adapter';

applyTheme('macro-light');
for (const [id, type, name] of [
  ['00000000-0000-4000-8000-000000000021', 'crm_contact', 'Example contact'],
  ['00000000-0000-4000-8000-000000000022', 'crm_company', 'Example company'],
])
  queryClient.setQueryData(previewKeys.item(id).queryKey, {
    id,
    type,
    name,
    rawName: name,
    access: 'access',
    loading: false,
  });
const groups = SETTINGS_TAB_GROUPS.filter(
  (group) => !group.items.some((item) => item.tab === 'Admin')
);
export function SelectiveSettingsFixture() {
  const [open, setOpen] = createSignal(true);
  const [page, setPage] = createSignal<SettingsTab | undefined>('CRM');
  const [search, setSearch] = createSignal('');
  const [selection, setSelection] = createSignal<SettingsSearchResult>();
  const [retired, setRetired] = createSignal(false);
  const [trashRemoval, setTrashRemoval] = createSignal<string>();
  const params = new URLSearchParams(location.search);
  const content = () => (
    <Suspense fallback={<Skeleton.Pane label="Loading" />}>
      <Show when={params.has('retirement')}>
        <Button
          onClick={async () => {
            setRetired(false);
            await cacheSessionGeneration.transition(async () => {
              await queryClient.cancelQueries();
              await queryPersistence.retire(crmProtectedQueryKey);
            });
            await queryClient.refetchQueries({ type: 'active' });
            setRetired(true);
          }}
        >
          Retire CRM cache
        </Button>
      </Show>
      <Show when={params.has('trash-read-fails')}>
        <Button onClick={failReads}>Fail CRM reads</Button>
      </Show>
      <Show when={params.has('restore-held')}>
        <Button onClick={releaseRestore}>Finish restore</Button>
      </Show>
      <Show when={params.has('count-held')}>
        <Button onClick={releaseCount}>Finish count</Button>
      </Show>
      <Show
        when={trashRemoval()}
        fallback={
          <CrmEmailPrivacySettings
            renderOverview={(body) => (
              <SettingsPage
                title="CRM"
                description="Manage email sharing and shape your team’s deal pipeline."
              >
                <Show when={params.has('policy-pending')}>
                  <Button onClick={finishPolicyRead}>Finish policy load</Button>
                </Show>
                <Show when={params.has('privacy-pending')}>
                  <Button onClick={finishPrivacyRead}>
                    Finish privacy load
                  </Button>
                </Show>
                {body}
                <EmailSyncSection />
                <Show when={params.has('removals')}>
                  <MailboxRemovalSettings onViewRemoval={setTrashRemoval} />
                </Show>
              </SettingsPage>
            )}
          />
        }
      >
        {(removalId) => (
          <TrashRemovalSettings
            removalId={removalId()}
            onBack={() => setTrashRemoval(undefined)}
          />
        )}
      </Show>
    </Suspense>
  );
  return (
    <div class="h-dvh bg-page text-ink font-sans">
      <output hidden data-testid="policy-calls">
        {JSON.stringify(policyCalls())}
      </output>
      <output hidden data-testid="last-change">
        {lastChange()}
      </output>
      <output hidden data-testid="toast">
        {lastToast()}
      </output>
      <output hidden data-testid="removal-calls">
        {JSON.stringify(removalCalls())}
      </output>
      <output hidden data-testid="retirement-complete">
        {String(retired())}
      </output>
      <Show
        when={!isTouchDevice()}
        fallback={
          <MobileSettingsSheet
            open={open()}
            page={page()}
            groups={groups}
            name="Example member"
            email="member@example.com"
            avatar="M"
            onClose={() => setOpen(false)}
            onNavigate={setPage}
            onLogout={() => {}}
            renderPage={content}
          />
        }
      >
        <ViewShell.Root main={{ preferredWidth: 960 }}>
          <ViewShell.Aside>
            <SettingsSidebar
              groups={groups}
              results={searchSettings(groups, search())}
              searchable
              searchQuery={search()}
              onSearchQueryChange={setSearch}
              isItemActive={(tab) => tab === 'CRM'}
              onSelect={() => {}}
              onSelectResult={setSelection}
            />
          </ViewShell.Aside>
          <ViewShell.Main>
            <SettingsSearchTarget result={selection()}>
              {content()}
            </SettingsSearchTarget>
          </ViewShell.Main>
        </ViewShell.Root>
      </Show>
    </div>
  );
}
