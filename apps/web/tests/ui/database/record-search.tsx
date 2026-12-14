import '@fontsource-variable/inter';
import '../../../src/index.css';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Dialog } from '@ui';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import {
  PickedRecord,
  RecordSearch,
} from '../../../src/features/crm/components/record-search';
import type { RecordOption } from '../../../src/features/crm/core/pipeline-record';
import { macroLightTheme } from '../../../src/features/theme/themes/macro-light';
import { themeCssVars } from '../../../src/features/theme/utils/themeCssVars';

// This CRM fixture shares the existing database browser CI harness; it renders
// Add deal's company search and its chosen company row, in Add deal's field
// boxes inside the production dialog (a drawer on a phone), without starting
// an app stack or backend.
const long: RecordOption = {
  id: '10000000-0000-4000-8000-000000000020',
  name: 'Northwind Regional Logistics and Freight Holdings',
  detail: 'northwind-regional-logistics.example',
};
const short: RecordOption = {
  id: '10000000-0000-4000-8000-000000000021',
  name: 'Ox',
  detail: 'a-rather-long-domain-name-for-the-add-deal-layout-check.example',
};
const FIELD =
  'flex min-h-9 flex-col justify-center gap-2 rounded-lg border border-edge-frame bg-control px-2.5 py-1.5 [&_input]:text-[13px] [&_input]:font-normal [&_svg]:size-4';
for (const [key, token] of Object.entries(themeCssVars(macroLightTheme)))
  document.documentElement.style.setProperty(key, token);
const root = document.getElementById('root');
if (!root) throw new Error('Record search fixture root missing');

function AddDeal() {
  const [content, setContent] = createSignal<HTMLElement>();
  return (
    <Dialog
      open
      class="sm:w-140"
      onOpenChange={() => {}}
      contentRef={setContent}
      aria-label="Add deal"
    >
      <div class="flex flex-col gap-5 px-5 py-5">
        <section aria-label="Find a company" class={FIELD}>
          <RecordSearch
            recordType="company"
            options={[long, short]}
            loading={false}
            mount={content()}
            onPick={() => {}}
            onCreate={() => {}}
          />
        </section>
        <section aria-label="Long company" class={FIELD}>
          <PickedRecord
            recordType="company"
            record={long}
            disabled={false}
            onChange={() => {}}
          />
        </section>
        <section aria-label="Short company" class={FIELD}>
          <PickedRecord
            recordType="company"
            record={short}
            disabled={false}
            onChange={() => {}}
          />
        </section>
      </div>
    </Dialog>
  );
}

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <main class="bg-panel p-4 text-ink">
        <AddDeal />
      </main>
    </QueryClientProvider>
  ),
  root
);
