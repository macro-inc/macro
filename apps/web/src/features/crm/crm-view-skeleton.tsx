import { ViewSkeleton } from '@app/components/view-shell/ViewSkeleton';
import { t } from '@app/lib/i18n';
import { CrmListSkeleton } from './components/list-state';

/** Customers while its code loads: the CRM sidebar and the companies list. */
export function CrmViewSkeleton() {
  return (
    <ViewSkeleton.Root asidePreferenceKey="crm" main={{ min: 320 }}>
      <ViewSkeleton.Sidebar title={t('nav.customers')} createLabel="New" />
      <ViewSkeleton.Main
        title="Companies"
        controls={[2, 'People', '+ New ⌄', 1]}
        searchPlaceholder="Search companies"
      >
        <CrmListSkeleton label="Loading companies" count={10} />
      </ViewSkeleton.Main>
    </ViewSkeleton.Root>
  );
}
