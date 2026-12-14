import '@fontsource-variable/inter';
import '../../../src/index.css';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { EntityComposer } from '@ui';
import { render } from 'solid-js/web';
import {
  type CompanyOption,
  CompanySelect,
} from '../../../src/features/crm/components/company-select';
import { CreateVisibilityMenu } from '../../../src/features/crm/views/create-visibility-menu';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';

// This CRM fixture shares the existing database browser CI harness; it renders
// the production picker and visibility menu in New contact's properties row,
// without starting an app stack or backend.
const chosen: CompanyOption = {
  id: '10000000-0000-4000-8000-000000000010',
  name: 'Northwind Regional Logistics and Freight Holdings',
  domain: 'northwind-regional-logistics.example',
};
for (const [key, token] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(key, token);
const root = document.getElementById('root');
if (!root) throw new Error('Company picker fixture root missing');
render(
  () => (
    <QueryClientProvider client={queryClient}>
      <main class="bg-panel p-4 text-ink">
        <section aria-label="Company">
          <EntityComposer.Properties class="px-2">
            <CompanySelect
              companies={[chosen]}
              value={chosen}
              onChange={() => {}}
              loading={false}
            />
            <CreateVisibilityMenu
              value="team"
              disabled={false}
              onChange={() => {}}
            />
          </EntityComposer.Properties>
        </section>
      </main>
    </QueryClientProvider>
  ),
  root
);
