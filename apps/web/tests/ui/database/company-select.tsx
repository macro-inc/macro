import '@fontsource-variable/inter';
import '../../../src/index.css';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Dialog, EntityComposer } from '@ui';
import { createEffect, createSignal } from 'solid-js';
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
// without starting an app stack or backend. With `?view=dialog` it renders the
// picker and visibility menu inside the production dialog (a drawer on a
// phone) beside a field. A third row is a picker a form refused, as Add
// contact marks one with no company.
const long: CompanyOption = {
  id: '10000000-0000-4000-8000-000000000010',
  name: 'Northwind Regional Logistics and Freight Holdings',
  domain: 'northwind-regional-logistics.example',
};
const short: CompanyOption = {
  id: '10000000-0000-4000-8000-000000000011',
  name: 'Ox',
  domain: 'a-rather-long-domain-for-the-layout-check.example',
};
const companies = [long, short];
for (const [key, token] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(key, token);
const root = document.getElementById('root');
if (!root) throw new Error('Company picker fixture root missing');

function PropertiesRow(props: { label: string; value: CompanyOption }) {
  return (
    <section aria-label={props.label}>
      <EntityComposer.Properties class="px-2">
        <CompanySelect
          companies={companies}
          value={props.value}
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
  );
}

function RefusedRow() {
  return (
    <section aria-label="Refused company" class="flex flex-col gap-1">
      <EntityComposer.Properties class="px-2">
        <CompanySelect
          companies={companies}
          value={undefined}
          onChange={() => {}}
          loading={false}
          aria-invalid
          aria-describedby="refused-company-message"
        />
      </EntityComposer.Properties>
      <p id="refused-company-message" class="px-2 text-xs text-failure">
        Choose a company for this contact
      </p>
    </section>
  );
}

function InDialog() {
  const [open, setOpen] = createSignal(true);
  const [value, setValue] = createSignal<CompanyOption>(long);
  const [content, setContent] = createSignal<HTMLElement>();
  const [companyOpen, setCompanyOpen] = createSignal(false);
  const [visibilityOpen, setVisibilityOpen] = createSignal(false);
  createEffect(() => {
    document.body.dataset.dialogOpen = String(open());
  });
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Open New contact
      </button>
      <Dialog
        open={open()}
        onOpenChange={setOpen}
        contentRef={setContent}
        aria-label="New contact"
        // As New contact keeps its sheet open for its list and menu.
        onOutsidePointer={(event) => {
          if (companyOpen() || visibilityOpen()) event.preventDefault();
        }}
      >
        <div class="flex flex-col gap-3 p-4">
          <p class="py-6 text-sm text-ink-muted">Blank space</p>
          <input
            aria-label="Email"
            class="bg-transparent text-sm outline-none"
            placeholder="Email"
          />
          <EntityComposer.Properties class="px-2">
            <CompanySelect
              companies={companies}
              value={value()}
              onChange={setValue}
              onOpenChange={setCompanyOpen}
              loading={false}
              mount={content()}
            />
            <CreateVisibilityMenu
              value="team"
              disabled={false}
              onChange={() => {}}
              onOpenChange={setVisibilityOpen}
            />
          </EntityComposer.Properties>
        </div>
      </Dialog>
    </>
  );
}

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <main class="bg-panel p-4 text-ink">
        {new URLSearchParams(location.search).get('view') === 'dialog' ? (
          <InDialog />
        ) : (
          <>
            <PropertiesRow label="Long company" value={long} />
            <PropertiesRow label="Short company" value={short} />
            <RefusedRow />
          </>
        )}
      </main>
    </QueryClientProvider>
  ),
  root
);
