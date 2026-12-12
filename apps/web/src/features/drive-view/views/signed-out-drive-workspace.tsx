import { ViewBreadcrumbs, ViewShell } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { SplitRouter } from '@app/lib/split-router';
import { SplitPanel } from '@components/app/split-panel';
import { LoginButton } from '@core/component/TopBar/LoginButton';
import { EmptyStatePanel } from '@ui';
import { Show, Suspense } from 'solid-js';
import { DriveDetailSkeleton } from '../components/file-detail-skeleton';
import { useDriveDetailNavigation } from '../drive-detail-navigation';

export function SignedOutDriveWorkspace() {
  const navigation = useDriveDetailNavigation();
  return (
    <ViewBreadcrumbs.Root
      value={navigation.active()?.value ?? ''}
      onChange={navigation.popTo}
    >
      <SplitPanel.Root>
        <SplitPanel.Body>
          <ViewShell.Root>
            <ViewShell.Main>
              <Show
                when={navigation.active()}
                fallback={
                  <EmptyStatePanel
                    centered
                    title={t('drive.signedOutTitle')}
                    description={t('drive.signedOutDescription')}
                  >
                    <LoginButton />
                  </EmptyStatePanel>
                }
              >
                <Suspense fallback={<DriveDetailSkeleton />}>
                  <SplitRouter.Outlet />
                </Suspense>
              </Show>
            </ViewShell.Main>
          </ViewShell.Root>
        </SplitPanel.Body>
      </SplitPanel.Root>
    </ViewBreadcrumbs.Root>
  );
}
