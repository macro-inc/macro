import '../../../src/index.css';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { waitForFrames } from '@core/util/sleep';
import type { CrmCompanyEntity, CrmContactEntity } from '@entity';
import { Button, ImperativeDialogHost } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { render } from 'solid-js/web';
import { makeRecordVisibilityAction } from '../../../src/features/crm/crm-hide-action';
import type { EntityActionListState } from '../../../src/features/next-soup/actions/entity-action-context';
import type { SoupRow } from '../../../src/features/next-soup/create-soup-state';
import { SoupEntityActionDrawer } from '../../../src/features/soup/SoupEntityActionDrawer';

type ArchivableRecord = CrmCompanyEntity | CrmContactEntity;

const company = (
  id: string,
  name: string,
  hidden: boolean
): CrmCompanyEntity => ({
  type: 'crm_company',
  id,
  teamId: 'team-1',
  domains: [],
  name,
  ownerId: 'team-1',
  hidden,
  sortTs: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
});

const person = (
  id: string,
  name: string,
  hidden: boolean
): CrmContactEntity => ({
  type: 'crm_contact',
  id,
  teamId: 'team-1',
  name,
  ownerId: 'team-1',
  hidden,
  sortTs: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
});

const [records, setRecords] = createSignal<ArchivableRecord[]>([
  company('co-acme', 'Acme', false),
  company('co-globex', 'Globex', false),
  company('co-initech', 'Initech', true),
  company('co-umbrella', 'Umbrella', false),
  person('ct-ada', 'Ada', false),
  person('ct-bo', 'Bo', true),
  person('ct-cy', 'Cy', true),
]);
/** People archived with their company, which a restore of them alone leaves archived. */
const archivedWithCompany = new Set(['ct-cy']);
const [focused, setFocused] = createSignal<string>();
const [selected, setSelected] = createSignal<string[]>([]);
const [writes, setWrites] = createSignal(0);
const held: { answer: () => void; refuse: () => void }[] = [];

const setHidden = (id: string, hidden: boolean) =>
  new Promise<void>((resolve, reject) => {
    held.push({
      answer: () => {
        setRecords((list) =>
          list.map((entry) =>
            entry.id === id && !archivedWithCompany.has(id)
              ? { ...entry, hidden }
              : entry
          )
        );
        resolve();
      },
      refuse: () => reject(new Error('The server refused the write')),
    });
    setWrites((count) => count + 1);
  });

const rows = () =>
  records().map(
    (original, index) =>
      ({
        id: original.id,
        identityKey: original.id,
        original,
        index,
        group: undefined,
        getIsGrouped: () => false,
        getIsLoadMore: () => false,
        isFocused: () => focused() === original.id,
        isSelected: () => selected().includes(original.id),
      }) as SoupRow
  );

const soup: EntityActionListState = {
  focus: {
    id: focused,
    index: () => rows().findIndex((row) => row.id === focused()),
    set: setFocused,
  },
  items: {
    count: () => rows().length,
    at: (index) => rows()[index],
    get: (id) => rows().find((row) => row.id === id),
  },
  navigate: { peekOffset: () => undefined },
  selection: {
    clear: () => setSelected([]),
    select: (entity) =>
      setSelected((ids) =>
        ids.includes(entity.id) ? ids : [...ids, entity.id]
      ),
  },
  collapseEntity: { shouldCollapse: () => false, callback: () => undefined },
  // Like a Soup view's, after the dialog hands focus back to its opener.
  restoreFocus: async (entityId) => {
    await waitForFrames(2);
    document
      .querySelector<HTMLElement>(`[data-record="${entityId}"] button`)
      ?.focus();
  },
};

const action = makeRecordVisibilityAction({
  canManage: () => true,
  setCompanyHidden: setHidden,
  setContactHidden: setHidden,
  archivedWithCompany: async (id) => archivedWithCompany.has(id),
});
const selectedRecords = () =>
  records().filter((entry) => selected().includes(entry.id));
const [sheetFor, setSheetFor] = createSignal<ArchivableRecord>();
const sheetGroups = () => {
  const entry = sheetFor();
  const items = entry ? action.menuItems([entry], soup) : [];
  return items.length > 0 ? [{ items }] : [];
};

function Fixture() {
  return (
    <main class="flex flex-col gap-3 p-4">
      <ul aria-label="Records" class="flex flex-col gap-2">
        <For each={records()}>
          {(entry) => (
            <li
              class="flex items-center gap-2"
              data-record={entry.id}
              data-hidden={entry.hidden ? '' : undefined}
              data-focused={focused() === entry.id ? '' : undefined}
            >
              <Button
                variant="secondary"
                onClick={() => {
                  setFocused(entry.id);
                  action.menuItems([entry], soup)[0]?.onClick();
                }}
              >
                {`${entry.hidden ? 'Restore' : 'Archive'} ${entry.name}`}
              </Button>
              <Button
                variant="secondary"
                onClick={() => {
                  setFocused(entry.id);
                  setSheetFor(entry);
                }}
              >
                {`Actions for ${entry.name}`}
              </Button>
              <input
                type="checkbox"
                aria-label={`Select ${entry.name}`}
                checked={selected().includes(entry.id)}
                onChange={(event) => {
                  const checked = event.currentTarget.checked;
                  setSelected((ids) =>
                    checked
                      ? [...ids, entry.id]
                      : ids.filter((id) => id !== entry.id)
                  );
                }}
              />
            </li>
          )}
        </For>
      </ul>
      <Show when={selected().length > 0}>
        <section aria-label="Selection" class="flex gap-2">
          <For each={action.menuItems(selectedRecords(), soup)}>
            {(item) => (
              <Button variant="secondary" onClick={item.onClick}>
                {item.label}
              </Button>
            )}
          </For>
        </section>
      </Show>
      <output data-writes>{writes()}</output>
      <button type="button" data-answer onClick={() => held.shift()?.answer()}>
        Answer write
      </button>
      <button type="button" data-refuse onClick={() => held.shift()?.refuse()}>
        Refuse write
      </button>
      <SoupEntityActionDrawer
        entity={undefined}
        groups={sheetGroups()}
        open={sheetFor() !== undefined}
        onOpenChange={(open) => {
          if (!open) setSheetFor(undefined);
        }}
      />
      <ImperativeDialogHost />
      <ToastRegion />
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('missing #root');
render(() => <Fixture />, root);
