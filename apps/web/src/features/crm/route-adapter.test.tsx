import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  type SplitNavigateOptions,
  type SplitNavigationTarget,
  SplitRouter,
  type SplitRouter as SplitRouterInstance,
  type SplitRoutes,
} from '@app/lib/split-router';
import { createTestPolicy } from '@app/lib/split-router/tests/fixtures';
import { paneRoute } from '@app/routes/app-route';
import {
  appRoute,
  companiesRoute,
  crmItemRoute,
  crmPipelineItemRoute,
  crmPipelineRecordFileItemRoute,
  crmPipelineRecordItemRoute,
  crmPipelineRecordRoute,
  crmPipelineRoute,
  crmRecordFileItemRoute,
  crmRecordItemRoute,
  crmRecordRoute,
} from '@app/routes/routes';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { For, onCleanup } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { CrmRoute } from './context/workspace-context';
import { createCrmRoute } from './route-adapter';

vi.mock('@components/app/split-layout/componentRegistry', () => ({
  resolveComponent: vi.fn(() => ({ type: 'mock-component' })),
}));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

afterEach(cleanup);

let route: CrmRoute;
/** Each pane's route, in pane order. */
let mounted: CrmRoute[] = [];
let capture = vi.fn();
let activate = vi.fn();
let focusShown = vi.fn();

function Customers() {
  // Each split renders its own route; `route` is the last one mounted.
  const own = createCrmRoute({
    captureEntryState: capture,
    activate,
    focusShown,
  });
  route = own;
  mounted.push(own);
  return (
    <>
      <p data-testid="customers">
        {`tab:${own.tab()} section:${own.section() ?? '-'} records:${own
          .records()
          .map((record) => `${record.type}:${record.id}:${record.name}`)
          .join(',')}`}
      </p>
      <p data-testid="item">{own.item()?.name ?? '-'}</p>
      <p data-testid="comment">{own.commentTarget()?.commentId ?? '-'}</p>
    </>
  );
}

const routes: SplitRoutes = {
  definitions: [
    {
      ...appRoute,
      children: [
        {
          ...companiesRoute,
          component: Customers,
          children: [
            {
              ...crmPipelineRoute,
              children: [
                crmPipelineItemRoute,
                crmPipelineRecordRoute,
                crmPipelineRecordItemRoute,
                crmPipelineRecordFileItemRoute,
              ],
            },
            crmItemRoute,
            crmRecordRoute,
            crmRecordItemRoute,
            crmRecordFileItemRoute,
          ],
        },
      ],
    },
  ],
  defaultRoute: () => paneRoute({ id: companiesRoute.id, params: {} }),
};

function renderCustomers(url: string) {
  capture = vi.fn();
  activate = vi.fn();
  focusShown = vi.fn();
  mounted = [];
  const history = createMemoryHistory(url);
  const testPolicy = createTestPolicy();
  let router: SplitRouterInstance | undefined;
  render(() => {
    const created = createSplitRouter({
      routes,
      history,
      paneStore: createMemoryPaneStore(),
      policy: testPolicy.policy,
    });
    router = created;
    onCleanup(() => created.dispose());
    return (
      <SplitRouter.Root router={created}>
        <For each={created.panes()}>
          {(pane) => <SplitRouter.Outlet pane={pane} />}
        </For>
      </SplitRouter.Root>
    );
  });
  const pane = () => router!.panes()[0]!;
  return {
    url: () => {
      const location = history.read();
      return `${location.path}${location.search ?? ''}`;
    },
    shows: (text: string) =>
      vi.waitFor(() =>
        expect(screen.getByTestId('customers').textContent).toBe(text)
      ),
    canGo: (delta: number) => router!.canGo(pane(), delta),
    activated: testPolicy.activated,
    paneAt: (index: number) => router!.panes()[index]!,
    settled: () => router!.settled(),
    activatePane: (index: number) =>
      router!.activatePane(router!.panes()[index]!),
    go: (delta: number) => router!.navigatePane(pane(), delta),
    navigate: (path: string) => router!.navigatePane(pane(), path),
    navigatePaneAt: (
      index: number,
      to: SplitNavigationTarget,
      options?: SplitNavigateOptions
    ) => router!.navigatePane(router!.panes()[index]!, to, options),
  };
}

const acme = { type: 'company' as const, id: 'acme', name: 'Acme' };
const maya = { type: 'contact' as const, id: 'maya', name: 'Maya' };

it('opens a People contact at its own URL and returns to the list entry', async () => {
  const { url, shows, canGo } = renderCustomers('/companies?s0.crm.tab=people');
  await shows('tab:people section:- records:');

  route.open([maya]);
  await shows('tab:people section:- records:contact:maya:Maya');
  expect(url()).toBe('/companies/contact/maya?s0.crm.tab=people');

  route.close();
  await shows('tab:people section:- records:');
  expect(url()).toBe('/companies?s0.crm.tab=people');
  // It went back to the list's entry rather than adding one.
  expect(canGo(-1)).toBe(false);
  expect(canGo(1)).toBe(true);
});

it('keeps the trail with each record and its tab in the path', async () => {
  const { url, shows } = renderCustomers('/companies');
  route.open([acme]);
  await shows('tab:active section:- records:company:acme:Acme');

  route.open([acme, maya]);
  await shows(
    'tab:active section:- records:company:acme:Acme,contact:maya:Maya'
  );
  expect(url()).toBe('/companies/contact/maya');

  route.setSection('emails');
  await shows(
    'tab:active section:emails records:company:acme:Acme,contact:maya:Maya'
  );
  expect(url()).toBe('/companies/contact/maya/emails');

  route.setSection('overview');
  await shows(
    'tab:active section:- records:company:acme:Acme,contact:maya:Maya'
  );
  expect(url()).toBe('/companies/contact/maya');
});

it('follows a link to a record into the split already showing it', async () => {
  const { activated, paneAt, settled } = renderCustomers(
    '/companies/company/acme/~/companies/contact/maya'
  );
  const panes = () =>
    screen.getAllByTestId('customers').map((pane) => pane.textContent);
  await vi.waitFor(() =>
    expect(panes()).toEqual([
      'tab:active section:- records:company:acme:',
      'tab:active section:- records:contact:maya:',
    ])
  );

  // The contact's company link goes to the split showing the company.
  mounted[1]!.open([maya, acme]);
  await settled();

  expect(activated).toEqual([paneAt(0)]);
  expect(focusShown).toHaveBeenCalledTimes(1);
  expect(panes()).toEqual([
    'tab:active section:- records:company:acme:',
    'tab:active section:- records:contact:maya:',
  ]);
});

it('follows a link to a record in place when no other split shows it', async () => {
  const { url, shows, canGo } = renderCustomers('/companies/contact/maya');
  await shows('tab:active section:- records:contact:maya:');

  route.open([maya, acme]);
  await shows(
    'tab:active section:- records:contact:maya:Maya,company:acme:Acme'
  );
  expect(focusShown).not.toHaveBeenCalled();
  expect(url()).toBe('/companies/company/acme');
  expect(canGo(-1)).toBe(true);
});

it.each([
  {
    name: 'People',
    listUrl: '/companies?s1.crm.tab=people',
    listText: 'tab:people section:- records:',
    openUrl: '/companies/contact/maya/emails',
    openText: 'tab:active section:emails records:contact:maya:',
    record: maya,
  },
  {
    name: 'People when the existing split also carries a CRM tab',
    listUrl: '/companies?s1.crm.tab=people',
    listText: 'tab:people section:- records:',
    openUrl: '/companies/contact/maya/emails?s0.crm.tab=people',
    openText: 'tab:people section:emails records:contact:maya:',
    record: maya,
  },
  {
    name: 'Companies',
    listUrl: '/companies',
    listText: 'tab:active section:- records:',
    openUrl: '/companies/company/acme/team',
    openText: 'tab:active section:team records:company:acme:',
    record: acme,
  },
  {
    name: 'a pipeline',
    listUrl: '/companies/pipeline/sales',
    listText: 'tab:pipeline:sales section:- records:',
    openUrl: '/companies/company/acme/emails',
    openText: 'tab:active section:emails records:company:acme:',
    record: acme,
  },
])(
  'reuses and focuses a split already showing a record opened from $name without leaking the list tab',
  async ({ listUrl, listText, openUrl, openText, record }) => {
    const openPath = openUrl.split('?')[0];
    const openQuery = openUrl.includes('?') ? openUrl.split('?')[1] : '';
    const listPath = listUrl.split('?')[0];
    const listQuery = listUrl.includes('?') ? listUrl.split('?')[1] : '';
    const combinedQuery = [openQuery, listQuery].filter(Boolean).join('&');
    const initialUrl = `${openPath}/~${listPath}${combinedQuery ? `?${combinedQuery}` : ''}`;

    for (const activeIndex of [0, 1]) {
      const { activated, activatePane, paneAt, settled, url } =
        renderCustomers(initialUrl);
      const panes = () =>
        screen.getAllByTestId('customers').map((pane) => pane.textContent);
      await vi.waitFor(() => expect(panes()).toEqual([openText, listText]));
      activatePane(activeIndex);
      const before = activated.length;
      let activatedWhenSourceActivated: number | undefined;
      activate.mockImplementation(() => {
        activatedWhenSourceActivated = activated.length;
      });

      mounted[1]!.open([record]);
      await settled();

      expect(activate).toHaveBeenCalledTimes(1);
      expect(activatedWhenSourceActivated).toBe(before);
      expect(activated.slice(before)).toEqual([paneAt(0)]);
      expect(focusShown).toHaveBeenCalledTimes(1);
      expect(panes()).toEqual([openText, listText]);
      expect(url()).toBe(initialUrl);
      cleanup();
    }
  }
);

it("shows the company a merged one went into in the merged one's place", async () => {
  const { url, shows, canGo } = renderCustomers('/companies/company/merged');
  await shows('tab:active section:- records:company:merged:');

  route.openMerged({ type: 'company', id: 'acme' });
  await shows('tab:active section:- records:company:acme:');
  expect(url()).toBe('/companies/company/acme');
  expect(canGo(-1)).toBe(false);
});

it('goes back to the company that stays when the trail already passed it', async () => {
  const { url, shows } = renderCustomers('/companies');
  route.open([acme, maya, { type: 'company', id: 'merged', name: '' }]);
  await shows(
    'tab:active section:- records:company:acme:Acme,contact:maya:Maya,company:merged:'
  );

  route.openMerged({ type: 'company', id: 'acme' });
  await shows('tab:active section:- records:company:acme:Acme');
  expect(url()).toBe('/companies/company/acme');
});

it('steps back to where a merged company was opened from when another split shows the one it went into', async () => {
  const { activated, paneAt, settled } = renderCustomers(
    '/companies/company/acme/~/companies/contact/maya'
  );
  const panes = () =>
    screen.getAllByTestId('customers').map((pane) => pane.textContent);
  await vi.waitFor(() => expect(panes()).toHaveLength(2));
  mounted[1]!.open([{ type: 'company', id: 'merged', name: '' }]);
  await vi.waitFor(() =>
    expect(panes()[1]).toBe('tab:active section:- records:company:merged:')
  );

  mounted.at(-1)!.openMerged({ type: 'company', id: 'acme' });
  await settled();

  await vi.waitFor(() =>
    expect(panes()).toEqual([
      'tab:active section:- records:company:acme:',
      'tab:active section:- records:contact:maya:',
    ])
  );
  expect(activated.at(-1)).toBe(paneAt(0));
});

it('closes a split opened only for a merged company when another shows the one it went into', async () => {
  const { activated, paneAt, settled } = renderCustomers(
    '/companies/company/acme/~/companies/company/merged'
  );
  const panes = () =>
    screen.getAllByTestId('customers').map((pane) => pane.textContent);
  await vi.waitFor(() => expect(panes()).toHaveLength(2));

  mounted[1]!.openMerged({ type: 'company', id: 'acme' });
  await settled();

  await vi.waitFor(() =>
    expect(panes()).toEqual(['tab:active section:- records:company:acme:'])
  );
  expect(activated.at(-1)).toBe(paneAt(0));
});

it("shows the contact a merged one went into in the merged one's place", async () => {
  const { url, shows, canGo } = renderCustomers('/companies/contact/merged');
  await shows('tab:active section:- records:contact:merged:');

  route.openMerged({ type: 'contact', id: 'maya' });
  await shows('tab:active section:- records:contact:maya:');
  expect(url()).toBe('/companies/contact/maya');
  expect(canGo(-1)).toBe(false);
});

it('opens the record a merged one went into on the tab its link asked for', async () => {
  const contact = renderCustomers('/companies/contact/merged/tasks');
  await contact.shows('tab:active section:tasks records:contact:merged:');
  route.openMerged({ type: 'contact', id: 'maya' });
  await contact.shows('tab:active section:tasks records:contact:maya:');
  expect(contact.url()).toBe('/companies/contact/maya/tasks');
  cleanup();

  const company = renderCustomers('/companies/company/merged/team');
  await company.shows('tab:active section:team records:company:merged:');
  route.openMerged({ type: 'company', id: 'acme' });
  await company.shows('tab:active section:team records:company:acme:');
  expect(company.url()).toBe('/companies/company/acme/team');
});

it('shows the Discussion message a merged record was linked to on the one it went into', async () => {
  const { url, shows } = renderCustomers(
    '/companies/contact/merged?s0.crm-record.commentId=m1&s0.crm-record.seek=s1'
  );
  await shows('tab:active section:- records:contact:merged:');

  route.openMerged({ type: 'contact', id: 'maya' });
  await shows('tab:active section:- records:contact:maya:');
  expect(screen.getByTestId('comment').textContent).toBe('m1');
  const search = new URLSearchParams(url().split('?')[1]);
  expect(url().split('?')[0]).toBe('/companies/contact/maya');
  expect(search.get('s0.crm-record.commentId')).toBe('m1');
  // A new seek scrolls the Discussion of the record that stays to it.
  expect(search.get('s0.crm-record.seek')).not.toBe('s1');
});

it('goes back to the contact that stays when the trail already passed it', async () => {
  const { url, shows } = renderCustomers('/companies');
  route.open([acme, maya, { type: 'contact', id: 'merged', name: '' }]);
  await shows(
    'tab:active section:- records:company:acme:Acme,contact:maya:Maya,contact:merged:'
  );

  route.openMerged({ type: 'contact', id: 'maya' });
  await shows(
    'tab:active section:- records:company:acme:Acme,contact:maya:Maya'
  );
  expect(url()).toBe('/companies/contact/maya');
});

it('keeps a company of the same id as the contact a merged one went into in the trail', async () => {
  const { shows } = renderCustomers('/companies');
  route.open([
    { type: 'company', id: 'maya', name: 'Maya Co' },
    { type: 'contact', id: 'merged', name: '' },
  ]);
  await shows(
    'tab:active section:- records:company:maya:Maya Co,contact:merged:'
  );

  route.openMerged({ type: 'contact', id: 'maya' });
  await shows(
    'tab:active section:- records:company:maya:Maya Co,contact:maya:'
  );
});

it('closes a split opened only for a merged contact when another shows the one it went into', async () => {
  const { activated, paneAt, settled } = renderCustomers(
    '/companies/contact/maya/~/companies/contact/merged'
  );
  const panes = () =>
    screen.getAllByTestId('customers').map((pane) => pane.textContent);
  await vi.waitFor(() => expect(panes()).toHaveLength(2));

  mounted[1]!.openMerged({ type: 'contact', id: 'maya' });
  await settled();

  await vi.waitFor(() =>
    expect(panes()).toEqual(['tab:active section:- records:contact:maya:'])
  );
  expect(activated.at(-1)).toBe(paneAt(0));
});

it('brings up Overview at the message when another split hands a message to a record on another tab', async () => {
  const { navigatePaneAt, settled, canGo, url } = renderCustomers(
    '/companies/company/acme/emails/~/companies'
  );
  const panes = () =>
    screen.getAllByTestId('customers').map((pane) => pane.textContent);
  const comments = () =>
    screen.getAllByTestId('comment').map((pane) => pane.textContent);
  await vi.waitFor(() =>
    expect(panes()).toEqual([
      'tab:active section:emails records:company:acme:',
      'tab:active section:- records:',
    ])
  );

  await navigatePaneAt(
    1,
    {
      route: crmRecordRoute,
      params: { recordType: 'company', recordId: 'acme' },
    },
    { search: { 'crm-record': { commentId: ['m1'], seek: ['s2'] } } }
  );
  await settled();

  await vi.waitFor(() =>
    expect(panes()).toEqual([
      'tab:active section:- records:company:acme:',
      'tab:active section:- records:',
    ])
  );
  expect(comments()).toEqual(['m1', '-']);
  expect(url()).toContain('s0.crm-record.commentId=m1');
  // Back returns to the tab the split was on.
  expect(canGo(-1)).toBe(true);
});

it('brings up Overview at the message when a merged record hands its message to a split on another tab', async () => {
  const { settled } = renderCustomers(
    '/companies/contact/maya/tasks/~/companies/contact/merged?s1.crm-record.commentId=m1&s1.crm-record.seek=s1'
  );
  const panes = () =>
    screen.getAllByTestId('customers').map((pane) => pane.textContent);
  await vi.waitFor(() => expect(panes()).toHaveLength(2));

  mounted[1]!.openMerged({ type: 'contact', id: 'maya' });
  await settled();

  await vi.waitFor(() =>
    expect(panes()).toEqual(['tab:active section:- records:contact:maya:'])
  );
  expect(screen.getByTestId('comment').textContent).toBe('m1');
});

it('shows a record link on its own, without a trail', async () => {
  const { url, shows, canGo } = renderCustomers('/companies/company/acme/team');
  await shows('tab:active section:team records:company:acme:');

  // No list entry precedes it, so the list opens as a new entry.
  route.close();
  await shows('tab:active section:- records:');
  expect(url()).toBe('/companies');
  expect(canGo(-1)).toBe(true);
});

it('opens pipelines and their records under the pipeline path', async () => {
  const { url, shows } = renderCustomers('/companies');
  route.setTab('pipeline:sales');
  await shows('tab:pipeline:sales section:- records:');
  expect(url()).toBe('/companies/pipeline/sales');

  route.open([acme]);
  await shows('tab:pipeline:sales section:- records:company:acme:Acme');
  expect(url()).toBe('/companies/pipeline/sales/company/acme');

  route.close();
  await shows('tab:pipeline:sales section:- records:');
  expect(url()).toBe('/companies/pipeline/sales');

  route.setTab('people');
  await shows('tab:people section:- records:');
  expect(url()).toBe('/companies?s0.crm.tab=people');
});

it('shows another list in place of an open record', async () => {
  const { url, shows, go } = renderCustomers('/companies');
  route.open([acme]);
  await shows('tab:active section:- records:company:acme:Acme');

  route.setTab('people');
  await shows('tab:people section:- records:');
  expect(url()).toBe('/companies?s0.crm.tab=people');

  // Back returns to the record, with its trail.
  await go(-1);
  await shows('tab:active section:- records:company:acme:Acme');
  expect(url()).toBe('/companies/company/acme');
});

it('shows a linked Discussion message only on the record it was asked for', async () => {
  const { url, shows } = renderCustomers(
    '/companies/company/acme?s0.crm-record.commentId=m1&s0.crm-record.seek=s1'
  );
  await shows('tab:active section:- records:company:acme:');
  expect(screen.getByTestId('comment').textContent).toBe('m1');

  route.open([acme, maya]);
  await shows(
    'tab:active section:- records:company:acme:Acme,contact:maya:Maya'
  );
  expect(screen.getByTestId('comment').textContent).toBe('-');
  expect(url()).toBe('/companies/contact/maya');
});

it('keeps an activity item in its source list across close and forward', async () => {
  const { url, shows, canGo, go } = renderCustomers(
    '/companies?s0.crm.tab=tasks'
  );
  await shows('tab:tasks section:- records:');
  expect(
    route.openItem({
      type: 'document',
      id: 'task-1',
      name: 'Follow up',
      fileType: 'md',
      subType: { type: 'task' },
    })
  ).toBe(true);
  await vi.waitFor(() =>
    expect(screen.getByTestId('item').textContent).toBe('Follow up')
  );
  expect(url()).toBe('/companies/document/task-1/md/task?s0.crm.tab=tasks');
  route.closeItem();
  await vi.waitFor(() =>
    expect(screen.getByTestId('item').textContent).toBe('-')
  );
  expect(url()).toBe('/companies?s0.crm.tab=tasks');
  expect(canGo(-1)).toBe(false);
  expect(canGo(1)).toBe(true);
  await go(1);
  await vi.waitFor(() =>
    expect(screen.getByTestId('item').textContent).toBe('Follow up')
  );
});

it('retains a record trail, Files section and pipeline source for a note', async () => {
  const { url, shows, go } = renderCustomers('/companies/pipeline/sales');
  await shows('tab:pipeline:sales section:- records:');
  route.open([acme, maya]);
  await shows(
    'tab:pipeline:sales section:- records:company:acme:Acme,contact:maya:Maya'
  );
  route.setSection('files');
  await shows(
    'tab:pipeline:sales section:files records:company:acme:Acme,contact:maya:Maya'
  );
  route.openItem({
    type: 'document',
    id: 'note-1',
    name: 'Note',
    fileType: 'md',
  });
  await vi.waitFor(() =>
    expect(screen.getByTestId('item').textContent).toBe('Note')
  );
  expect(url()).toBe(
    '/companies/pipeline/sales/contact/maya/files/document/note-1/md'
  );
  await shows(
    'tab:pipeline:sales section:files records:company:acme:Acme,contact:maya:Maya'
  );
  route.closeItem();
  await vi.waitFor(() =>
    expect(screen.getByTestId('item').textContent).toBe('-')
  );
  expect(url()).toBe('/companies/pipeline/sales/contact/maya/files');
  await go(1);
  await vi.waitFor(() =>
    expect(screen.getByTestId('item').textContent).toBe('Note')
  );
});

it('opens a contact task at its compact URL and restores its trail on forward', async () => {
  const { url, shows, canGo, go } = renderCustomers(
    '/companies?s0.crm.tab=people'
  );
  await shows('tab:people section:- records:');
  route.open([acme, maya]);
  await shows(
    'tab:people section:- records:company:acme:Acme,contact:maya:Maya'
  );
  route.setSection('tasks');
  await shows(
    'tab:people section:tasks records:company:acme:Acme,contact:maya:Maya'
  );
  expect(
    route.openItem({
      type: 'document',
      id: 'task-1',
      name: 'Follow up',
      fileType: 'md',
      subType: { type: 'task' },
    })
  ).toBe(true);
  await vi.waitFor(() => expect(route.item()?.name).toBe('Follow up'));
  expect(url()).toBe('/companies/contact/maya/tasks/task-1?s0.crm.tab=people');
  expect(route.item()).toMatchObject({
    itemType: 'document',
    itemId: 'task-1',
    itemFileType: 'md',
    itemSubType: 'task',
  });
  route.closeItem();
  await vi.waitFor(() => expect(route.item()).toBeUndefined());
  expect(url()).toBe('/companies/contact/maya/tasks?s0.crm.tab=people');
  expect(canGo(1)).toBe(true);
  await go(1);
  await vi.waitFor(() => expect(route.item()?.name).toBe('Follow up'));
  await shows(
    'tab:people section:tasks records:company:acme:Acme,contact:maya:Maya'
  );
  expect(url()).toBe('/companies/contact/maya/tasks/task-1?s0.crm.tab=people');
});

it('opens a pipeline email at its compact URL and restores it after close', async () => {
  const { url, shows, canGo, go } = renderCustomers(
    '/companies/pipeline/sales'
  );
  route.open([acme]);
  await shows('tab:pipeline:sales section:- records:company:acme:Acme');
  route.setSection('emails');
  await shows('tab:pipeline:sales section:emails records:company:acme:Acme');
  expect(
    route.openItem({
      type: 'email',
      id: 'thread-1',
      name: 'Thread',
      ownerId: 'owner',
      isRead: true,
      isDraft: false,
      isImportant: false,
      done: false,
    })
  ).toBe(true);
  await vi.waitFor(() => expect(route.item()?.name).toBe('Thread'));
  expect(url()).toBe('/companies/pipeline/sales/company/acme/emails/thread-1');
  expect(route.item()).toMatchObject({ itemType: 'email', itemId: 'thread-1' });
  route.closeItem();
  await vi.waitFor(() => expect(route.item()).toBeUndefined());
  expect(url()).toBe('/companies/pipeline/sales/company/acme/emails');
  expect(canGo(1)).toBe(true);
  await go(1);
  await vi.waitFor(() => expect(route.item()?.name).toBe('Thread'));
  expect(url()).toBe('/companies/pipeline/sales/company/acme/emails/thread-1');
});

it.each([
  [
    '/companies/contact/maya/calls/call-2',
    'contact',
    'maya',
    'calls',
    'call',
    'call-2',
    '/companies/contact/maya/calls',
  ],
  [
    '/companies/pipeline/sales/company/acme/calls/call-1',
    'company',
    'acme',
    'calls',
    'call',
    'call-1',
    '/companies/pipeline/sales/company/acme/calls',
  ],
])(
  'reloads %s with inferred metadata and closes to its record section',
  async (path, type, id, section, itemType, itemId, parent) => {
    const { url, shows, canGo } = renderCustomers(path);
    const tab = path.includes('/pipeline/') ? 'pipeline:sales' : 'active';
    await shows(`tab:${tab} section:${section} records:${type}:${id}:`);
    expect(route.item()).toMatchObject({ itemType, itemId });
    route.closeItem();
    await vi.waitFor(() => expect(route.item()).toBeUndefined());
    expect(url()).toBe(parent);
    expect(canGo(-1)).toBe(true);
  }
);

it('keeps document metadata in Files and Notes URLs', async () => {
  const { url, shows } = renderCustomers('/companies');
  route.open([acme]);
  await shows('tab:active section:- records:company:acme:Acme');
  route.setSection('files');
  await shows('tab:active section:files records:company:acme:Acme');
  route.openItem({
    type: 'document',
    id: 'file-1',
    name: 'File',
    fileType: 'pdf',
  });
  await vi.waitFor(() => expect(route.item()?.name).toBe('File'));
  expect(url()).toBe('/companies/company/acme/files/document/file-1/pdf');
  route.closeItem();
  await vi.waitFor(() => expect(route.item()).toBeUndefined());
  route.setSection('overview');
  await shows('tab:active section:- records:company:acme:Acme');
  route.openItem({
    type: 'document',
    id: 'note-1',
    name: 'Note',
    fileType: 'md',
  });
  await vi.waitFor(() => expect(route.item()?.name).toBe('Note'));
  expect(url()).toBe('/companies/company/acme/document/note-1/md');
});

const thread = {
  type: 'email' as const,
  id: 'thread-1',
  name: 'Thread',
  ownerId: 'owner',
  isRead: true,
  isDraft: false,
  isImportant: false,
  done: false,
};
const call = {
  type: 'call' as const,
  id: 'call-1',
  name: 'Call',
  ownerId: 'owner',
  isActive: false,
  status: 'ATTENDED' as const,
  attended: true,
  participantIds: [],
};

it.each([
  ['an email', thread, '/companies/contact/maya/email/thread-1'],
  ['a call', call, '/companies/contact/maya/call/call-1'],
])(
  'opens %s from the Overview over it and closes back to the Overview',
  async (_kind, entity, itemUrl) => {
    const { url, shows, canGo, go } = renderCustomers('/companies');
    route.open([acme, maya]);
    await shows(
      'tab:active section:- records:company:acme:Acme,contact:maya:Maya'
    );
    expect(route.openItem(entity)).toBe(true);
    await vi.waitFor(() => expect(route.item()?.name).toBe(entity.name));
    expect(url()).toBe(itemUrl);
    expect(route.item()).toMatchObject({
      itemType: entity.type,
      itemId: entity.id,
    });
    await shows(
      'tab:active section:- records:company:acme:Acme,contact:maya:Maya'
    );

    route.closeItem();
    await vi.waitFor(() => expect(route.item()).toBeUndefined());
    expect(url()).toBe('/companies/contact/maya');
    expect(route.records()).toEqual([acme, maya]);
    expect(canGo(1)).toBe(true);
    await go(1);
    await vi.waitFor(() => expect(route.item()?.name).toBe(entity.name));
    expect(url()).toBe(itemUrl);
  }
);

it('reloads an email opened from the Overview with its record', async () => {
  const { shows } = renderCustomers(
    '/companies/pipeline/sales/company/acme/email/thread-1'
  );
  await shows('tab:pipeline:sales section:- records:company:acme:');
  expect(route.item()).toMatchObject({ itemType: 'email', itemId: 'thread-1' });
});

it('brings up the split already showing an email opened from the Overview', async () => {
  const { activated, paneAt, settled, url } = renderCustomers(
    '/companies/company/acme/~/companies/email/thread-1'
  );
  await vi.waitFor(() => expect(mounted).toHaveLength(2));
  const before = activated.length;

  expect(mounted[0]!.openItem(thread)).toBe(true);
  await settled();

  expect(activated.slice(before)).toEqual([paneAt(1)]);
  expect(url()).toBe('/companies/company/acme/~/companies/email/thread-1');
});

const task = {
  type: 'document' as const,
  id: 'task-1',
  name: 'Follow up',
  fileType: 'md',
  subType: { type: 'task' as const },
};
const note = {
  type: 'document' as const,
  id: 'note-1',
  name: 'Note',
  fileType: 'md',
};
const openedTask = {
  itemType: 'document',
  itemId: 'task-1',
  itemFileType: 'md',
  itemSubType: 'task',
};
const openedNote = {
  itemType: 'document',
  itemId: 'note-1',
  itemFileType: 'md',
  itemSubType: undefined,
};
const openedThread = { itemType: 'email', itemId: 'thread-1' };

it.each([
  ['Team', '', acme, 'team', task, openedTask, '/team/document/task-1/md/task'],
  ['Team', '', acme, 'team', thread, openedThread, '/team/email/thread-1'],
  ['Team', '', acme, 'team', note, openedNote, '/team/document/note-1/md'],
  [
    'Emails',
    '',
    acme,
    'emails',
    task,
    openedTask,
    '/emails/document/task-1/md/task',
  ],
  ['Emails', '', acme, 'emails', thread, openedThread, '/emails/thread-1'],
  [
    'Emails',
    '',
    acme,
    'emails',
    note,
    openedNote,
    '/emails/document/note-1/md',
  ],
  ['Tasks', '', acme, 'tasks', note, openedNote, '/tasks/document/note-1/md'],
  [
    'Calls',
    '',
    acme,
    'calls',
    task,
    openedTask,
    '/calls/document/task-1/md/task',
  ],
  ['Calls', '', acme, 'calls', thread, openedThread, '/calls/email/thread-1'],
  [
    'Projects',
    '',
    acme,
    'projects',
    task,
    openedTask,
    '/projects/document/task-1/md/task',
  ],
  [
    'a pipeline company’s Team',
    '/pipeline/sales',
    acme,
    'team',
    task,
    openedTask,
    '/team/document/task-1/md/task',
  ],
  [
    'a person’s Emails',
    '',
    maya,
    'emails',
    task,
    openedTask,
    '/emails/document/task-1/md/task',
  ],
] as const)(
  'opens a reference on %s as itself and closes back to that tab (%#)',
  async (_tab, source, record, section, entity, opened, itemPath) => {
    const { url, shows, go } = renderCustomers(`/companies${source}`);
    const tab = source ? 'tab:pipeline:sales' : 'tab:active';
    const records = `records:${record.type}:${record.id}:${record.name}`;
    const recordUrl = `/companies${source}/${record.type}/${record.id}`;
    route.open([record]);
    await shows(`${tab} section:- ${records}`);
    route.setSection(section);
    await shows(`${tab} section:${section} ${records}`);
    expect(route.openItem(entity)).toBe(true);
    await vi.waitFor(() => expect(route.item()?.name).toBe(entity.name));
    expect(url()).toBe(`${recordUrl}${itemPath}`);
    expect(route.item()).toMatchObject(opened);
    await shows(`${tab} section:${section} ${records}`);

    route.closeItem();
    await vi.waitFor(() => expect(route.item()).toBeUndefined());
    expect(url()).toBe(`${recordUrl}/${section}`);
    await go(1);
    await vi.waitFor(() => expect(route.item()?.name).toBe(entity.name));
    expect(url()).toBe(`${recordUrl}${itemPath}`);
  }
);

it('brings up the split already showing a task referenced on Team', async () => {
  const { activated, paneAt, settled, url } = renderCustomers(
    '/companies/company/acme/team/~/companies/document/task-1/md/task'
  );
  await vi.waitFor(() => expect(mounted).toHaveLength(2));
  const before = activated.length;

  expect(mounted[0]!.openItem(task)).toBe(true);
  await settled();

  expect(activated.slice(before)).toEqual([paneAt(1)]);
  expect(url()).toBe(
    '/companies/company/acme/team/~/companies/document/task-1/md/task'
  );
});

it('reloads a task opened from Team with its tab and closes back to Team', async () => {
  const { url, shows } = renderCustomers(
    '/companies/pipeline/sales/company/acme/team/document/task-1/md/task'
  );
  await shows('tab:pipeline:sales section:team records:company:acme:');
  expect(route.item()).toMatchObject(openedTask);
  route.closeItem();
  await vi.waitFor(() => expect(route.item()).toBeUndefined());
  expect(url()).toBe('/companies/pipeline/sales/company/acme/team');
});

it('opens a file with no file type as an unknown file, not a note', async () => {
  const { url, shows } = renderCustomers('/companies');
  route.open([acme]);
  await shows('tab:active section:- records:company:acme:Acme');
  route.setSection('files');
  await shows('tab:active section:files records:company:acme:Acme');
  route.openItem({ type: 'document', id: 'file-2', name: 'Attachment' });
  await vi.waitFor(() => expect(route.item()?.name).toBe('Attachment'));
  expect(url()).toBe('/companies/company/acme/files/document/file-2/unknown');
});

it.each([
  { active: 'the file', index: 1 },
  { active: 'Customers', index: 0 },
])(
  'brings up the split already showing a file when $active was active',
  async ({ index }) => {
    const { activated, activatePane, paneAt, settled, url } = renderCustomers(
      '/companies/company/acme/files/~/companies/document/file-1/pdf'
    );
    await vi.waitFor(() => expect(mounted).toHaveLength(2));
    activatePane(index);
    const before = activated.length;
    let activatedWhenCustomersActivated: number | undefined;
    activate.mockImplementation(() => {
      activatedWhenCustomersActivated = activated.length;
    });

    mounted[0]!.openItem({
      type: 'document',
      id: 'file-1',
      name: 'Contract',
      fileType: 'pdf',
    });
    await settled();

    // Customers takes activation first, so the click's own focus cannot take
    // it back after the router brings up the split showing the file.
    expect(activate).toHaveBeenCalledTimes(1);
    expect(activatedWhenCustomersActivated).toBe(before);
    expect(activated.slice(before)).toEqual([paneAt(1)]);
    expect(url()).toBe(
      '/companies/company/acme/files/~/companies/document/file-1/pdf'
    );
  }
);

it('activates Customers when it opens an item in its own split', async () => {
  const { url, shows } = renderCustomers('/companies/company/acme/files');
  await shows('tab:active section:files records:company:acme:');
  route.openItem({
    type: 'document',
    id: 'file-1',
    name: 'Contract',
    fileType: 'pdf',
  });
  await vi.waitFor(() => expect(route.item()?.name).toBe('Contract'));
  expect(activate).toHaveBeenCalledTimes(1);
  expect(url()).toBe('/companies/company/acme/files/document/file-1/pdf');
});

it('skips consecutive items when restoring the captured record section', async () => {
  const { url, shows, canGo, go } = renderCustomers(
    '/companies/pipeline/sales'
  );
  route.open([acme, maya]);
  await shows(
    'tab:pipeline:sales section:- records:company:acme:Acme,contact:maya:Maya'
  );
  route.setSection('files');
  await shows(
    'tab:pipeline:sales section:files records:company:acme:Acme,contact:maya:Maya'
  );
  route.openItem({
    type: 'document',
    id: 'file-1',
    name: 'File',
    fileType: 'pdf',
  });
  await vi.waitFor(() => expect(route.item()?.itemId).toBe('file-1'));
  route.openItem({
    type: 'document',
    id: 'note-1',
    name: 'Note',
    fileType: 'md',
  });
  await vi.waitFor(() => expect(route.item()?.itemId).toBe('note-1'));

  route.closeItem();
  await vi.waitFor(() => expect(route.item()).toBeUndefined());
  expect(url()).toBe('/companies/pipeline/sales/contact/maya/files');
  expect(route.records()).toEqual([acme, maya]);
  expect(canGo(1)).toBe(true);
  await go(1);
  expect(route.item()).toMatchObject({ itemId: 'file-1', itemFileType: 'pdf' });
  await go(1);
  expect(route.item()).toMatchObject({ itemId: 'note-1', itemFileType: 'md' });
});

it.each([
  [
    '/companies/contact/maya/tasks',
    '/companies/contact/maya/emails/thread-1',
    '/companies/contact/maya/emails',
  ],
  [
    '/companies/company/acme/emails',
    '/companies/contact/maya/emails/thread-1',
    '/companies/contact/maya/emails',
  ],
  [
    '/companies/pipeline/first/contact/maya/emails',
    '/companies/pipeline/second/contact/maya/emails/thread-1',
    '/companies/pipeline/second/contact/maya/emails',
  ],
  [
    '/companies?s0.crm.tab=notes',
    '/companies/email/thread-1?s0.crm.tab=email',
    '/companies?s0.crm.tab=email',
  ],
])(
  'does not restore an unrelated source entry at %s',
  async (source, item, parent) => {
    const { url, canGo, navigate } = renderCustomers(source);
    await navigate(item);
    await vi.waitFor(() => expect(route.item()?.itemId).toBe('thread-1'));
    route.closeItem();
    await vi.waitFor(() => expect(route.item()).toBeUndefined());
    expect(url()).toBe(parent);
    expect(canGo(1)).toBe(false);
  }
);

it('closes a directly loaded item to its record section without a prior entry', async () => {
  const { url, shows, canGo } = renderCustomers(
    '/companies/company/acme/emails/thread-1'
  );
  await shows('tab:active section:emails records:company:acme:');
  expect(route.item()?.itemId).toBe('thread-1');
  route.closeItem();
  await shows('tab:active section:emails records:company:acme:');
  await vi.waitFor(() => expect(route.item()).toBeUndefined());
  expect(url()).toBe('/companies/company/acme/emails');
  expect(canGo(-1)).toBe(true);
});

it.each(['metaKey', 'ctrlKey', 'shiftKey', 'altKey'])(
  'leaves %s item opens to the split navigation handler',
  async (modifier) => {
    const { shows, canGo } = renderCustomers('/companies?s0.crm.tab=tasks');
    await shows('tab:tasks section:- records:');
    expect(
      route.openItem(
        { type: 'document', id: 'task-1', name: 'Follow up', fileType: 'md' },
        new MouseEvent('click', { [modifier]: true })
      )
    ).toBe(false);
    expect(route.item()).toBeUndefined();
    expect(capture).not.toHaveBeenCalled();
    expect(canGo(-1)).toBe(false);
  }
);

it('returns to the activity list when its sidebar destination is selected again', async () => {
  const { url, shows, canGo } = renderCustomers('/companies?s0.crm.tab=notes');
  await shows('tab:notes section:- records:');
  route.openItem({
    type: 'document',
    id: 'note-1',
    name: 'Note',
    fileType: 'md',
  });
  await vi.waitFor(() => expect(route.item()).toBeDefined());
  route.close();
  await vi.waitFor(() => expect(route.item()).toBeUndefined());
  expect(url()).toBe('/companies?s0.crm.tab=notes');
  expect(canGo(-1)).toBe(false);
});
