import '@fontsource-variable/inter';
import '../../../src/index.css';
import '@entity/composed/ListEntity.css';
import { Entity, type EntityData } from '@entity';
import { SOUP_ROW_CLASS } from '@entity/composed/list-entity/row-geometry';
import type { LayoutProps } from '@entity/composed/list-entity/shared';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { cn } from '@ui/utils/classname';
import { type Component, For } from 'solid-js';
import { render } from 'solid-js/web';
import { CompanyGridLayout } from '../../../src/features/crm/views/company-grid-layout';
import { ContactGridLayout } from '../../../src/features/crm/views/contact-row';
import type {
  CrmCompanyEntity,
  CrmContactEntity,
} from '../../../src/features/entity/types/entity';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';

// This CRM fixture shares the existing database browser CI harness; it renders
// the People and Companies lists' wide rows, without starting an app stack or
// backend.
const SHORT_NAME = 'Ox Logistics';
const LONG_NAME =
  'Northwind Regional Logistics and Freight Holdings International';
const LONG_WEBSITE =
  'a-rather-long-website-for-the-people-and-companies-list-row-layout-check.example';
const TEAM = '10000000-0000-4000-8000-000000000030';

const contact = (
  id: string,
  name: string,
  email: string
): CrmContactEntity => ({
  type: 'crm_contact',
  id,
  name,
  email,
  ownerId: 'owner@example.com',
  teamId: TEAM,
  hidden: false,
});
const company = (
  id: string,
  name: string,
  domain: string
): CrmCompanyEntity => ({
  type: 'crm_company',
  id,
  name,
  ownerId: 'owner@example.com',
  teamId: TEAM,
  hidden: false,
  domains: [{ id: `${id}-domain`, companyId: id, domain }],
});

const people = [
  contact(
    '10000000-0000-4000-8000-000000000031',
    SHORT_NAME,
    `a-rather-long-mailbox-for-the-people-row-check@${LONG_WEBSITE}`
  ),
  contact(
    '10000000-0000-4000-8000-000000000032',
    LONG_NAME,
    'ops@northwind.example'
  ),
];
const companies = [
  company('10000000-0000-4000-8000-000000000033', SHORT_NAME, LONG_WEBSITE),
  company(
    '10000000-0000-4000-8000-000000000034',
    LONG_NAME,
    'northwind.example'
  ),
];

for (const [key, token] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(key, token);
const root = document.getElementById('root');
if (!root) throw new Error('List rows fixture root missing');

const layoutProps = (entity: EntityData): LayoutProps => ({
  entity,
  unread: false,
  isShared: false,
  hasNotifications: false,
  showHitSnippet: false,
  setSnippetContainerRef: () => {},
  chars: 0,
});

/** A list's wide rows, as `CrmListRow` wraps its record layout. */
function Rows(props: {
  label: string;
  entities: EntityData[];
  layout: Component<LayoutProps>;
}) {
  return (
    <section aria-label={props.label}>
      <For each={props.entities}>
        {(entity) => (
          <Entity.Root
            entity={entity}
            data-testid={entity.id}
            class={cn(
              SOUP_ROW_CLASS.wide,
              'soup-list-entity @container/entity w-[calc(100%-0.5rem)] mr-1 relative flex flex-col py-0.5 rounded-xl min-h-10 mx-(--soup-row-gutter)'
            )}
          >
            <props.layout {...layoutProps(entity)} />
          </Entity.Root>
        )}
      </For>
    </section>
  );
}

render(
  () => (
    <QueryClientProvider client={queryClient}>
      {/* With the default sidebar width, the app's icon rail and Customers
          sidebar take the first 314 px and leave 7 px on the right, so the
          rows get the app's width at any window width. */}
      <main class="ml-[314px] mr-[7px] flex flex-col gap-6 py-4">
        <Rows label="People" entities={people} layout={ContactGridLayout} />
        <Rows
          label="Companies"
          entities={companies}
          layout={CompanyGridLayout}
        />
      </main>
    </QueryClientProvider>
  ),
  root
);
