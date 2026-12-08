import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { t } from '@app/lib/i18n';
import { SettingsPageSkeleton } from './components/settings-skeletons';

/** Settings while its code loads: the searchable section sidebar and a page. */
export function SettingsViewSkeleton() {
  return (
    <ViewSkeleton.Root
      asidePreferenceKey="settings"
      main={{ preferredWidth: 960 }}
    >
      <ViewSkeleton.Sidebar title={t('settingsNav.settings')} search />
      <ViewSkeleton.Main>
        <SettingsPageSkeleton />
      </ViewSkeleton.Main>
    </ViewSkeleton.Root>
  );
}
