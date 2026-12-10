import '../../../src/index.css';
import { fireAndForget } from '@core/util/fireAndForget';
import { waitForFrames } from '@core/util/sleep';
import type { CrmCompanyEntity } from '@entity';
import { Button, ImperativeDialogHost } from '@ui';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { makeHideCompanyAction } from '../../../src/features/crm/crm-hide-action';
import type { EntityActionListState } from '../../../src/features/next-soup/actions/entity-action-context';
import type { SoupRow } from '../../../src/features/next-soup/create-soup-state';
import { SoupEntityActionDrawer } from '../../../src/features/soup/SoupEntityActionDrawer';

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

const [companies, setCompanies] = createSignal([
  company('co-acme', 'Acme', false),
  company('co-globex', 'Globex', false),
  company('co-initech', 'Initech', true),
]);
const [focused, setFocused] = createSignal<string>();
const [writes, setWrites] = createSignal(0);
const held: { answer: () => void; refuse: () => void }[] = [];

const setHidden = (companyId: string, hidden: boolean) =>
  new Promise<void>((resolve, reject) => {
    held.push({
      answer: () => {
        setCompanies((list) =>
          list.map((entry) =>
            entry.id === companyId ? { ...entry, hidden } : entry
          )
        );
        resolve();
      },
      refuse: () => reject(new Error('The server refused the write')),
    });
    setWrites((count) => count + 1);
  });

const rows = () =>
  companies().map(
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
        isSelected: () => false,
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
  selection: { clear: () => undefined },
  collapseEntity: { shouldCollapse: () => false, callback: () => undefined },
  // Like a Soup view's, after the dialog hands focus back to its opener.
  restoreFocus: async (entityId) => {
    await waitForFrames(2);
    document
      .querySelector<HTMLElement>(`[data-company="${entityId}"] button`)
      ?.focus();
  },
};

const action = makeHideCompanyAction({ canManage: () => true, setHidden });
const [sheetFor, setSheetFor] = createSignal<CrmCompanyEntity>();
const sheetGroups = () => {
  const entry = sheetFor();
  const item = entry && action.menuItem([entry], soup);
  return item ? [{ items: [item] }] : [];
};

function Fixture() {
  return (
    <main class="flex flex-col gap-3 p-4">
      <ul aria-label="Companies" class="flex flex-col gap-2">
        <For each={companies()}>
          {(entry) => (
            <li
              data-company={entry.id}
              data-hidden={entry.hidden ? '' : undefined}
              data-focused={focused() === entry.id ? '' : undefined}
            >
              <Button
                variant="secondary"
                onClick={() => {
                  setFocused(entry.id);
                  fireAndForget(
                    action.executeWithSoup([entry], soup),
                    'crm-list-archive-fixture'
                  );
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
            </li>
          )}
        </For>
      </ul>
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
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('missing #root');
render(() => <Fixture />, root);
