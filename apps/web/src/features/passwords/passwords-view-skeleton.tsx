import { ViewShell } from '@app/components/view-shell';
import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { t } from '@app/lib/i18n';

/**
 * The vault's sidebar (title, New menu, folders) and list header: title,
 * then the type filter, grouping, New menu and search islands.
 */
function PasswordsSkeletonPanes() {
  return (
    <>
      <ViewSkeleton.Sidebar
        title={t('passwords.title')}
        createLabel={t('create.new')}
      >
        <ViewSkeleton.Rows label={t('passwords.loading')} class="mt-3" />
      </ViewSkeleton.Sidebar>
      <ViewSkeleton.Main
        title={t('passwords.all')}
        controls={[1, 1, `+ ${t('create.new')} ⌄`, 1]}
      >
        <ViewSkeleton.Rows label={t('passwords.loading')} class="px-2" />
      </ViewSkeleton.Main>
    </>
  );
}

/** Passwords while its code or feature flag loads, in its own split panel. */
export function PasswordsViewSkeleton() {
  return (
    <ViewSkeleton.Root
      asidePreferenceKey="passwords"
      main={{ preferredWidth: 480 }}
    >
      <PasswordsSkeletonPanes />
    </ViewSkeleton.Root>
  );
}

/** Passwords while its team or vault loads, inside the view's split panel. */
export function PasswordsSkeleton() {
  return (
    <ViewShell.Root
      class="h-full min-h-0"
      asidePreferenceKey="passwords"
      aside={{ preserveDuringResize: false }}
      main={{ preferredWidth: 480 }}
      resizable
    >
      <PasswordsSkeletonPanes />
    </ViewShell.Root>
  );
}
