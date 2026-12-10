import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import { createResource, For } from 'solid-js';
import { z } from 'zod';
import type { DevtoolsTab } from '../../../../src/features/devtools/core/tab';

const snapshotSchema = z.object({ rows: z.array(z.string()) });

/** A tab that lists the `sheet` fixture's rows under its own title. */
function tab(
  definition: Pick<
    DevtoolsTab,
    'id' | 'title' | 'order' | 'phone' | 'available'
  >
): DevtoolsTab {
  return {
    ...definition,
    component: (props) => {
      const [rows] = createResource(
        async () =>
          snapshotSchema.parse(await props.client.snapshot('sheet')).rows
      );

      return (
        <div class="min-h-0 flex-1 overflow-auto px-3">
          <SheetGroup aria-label={definition.title}>
            <For each={rows()}>
              {(row) => (
                <SheetRow>
                  {definition.title}: {row}
                </SheetRow>
              )}
            </For>
          </SheetGroup>
        </div>
      );
    },
  };
}

/**
 * Tabs for the sheet spec, out of order on purpose. The sheet must show the
 * two phone tabs, early then late, and neither of the other two.
 */
export const SHEET_SPEC_TABS: DevtoolsTab[] = [
  tab({ id: 'sheet-late', title: 'Phone late', order: 9002, phone: true }),
  tab({ id: 'sheet-desktop', title: 'Desktop only', order: 9000 }),
  tab({ id: 'sheet-early', title: 'Phone early', order: 9001, phone: true }),
  tab({
    id: 'sheet-unavailable',
    title: 'Phone unavailable',
    order: 9003,
    phone: true,
    available: () => false,
  }),
];
