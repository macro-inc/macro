import {
  createMemoryHistory,
  createMemoryPaneStore,
  createSplitRouter,
  type SplitRoutes,
} from '@app/lib/split-router';
import { createTestPolicy } from '@app/lib/split-router/tests/fixtures';
import {
  appRoute,
  baseRoute,
  companiesRoute,
  crmRecordRoute,
  homeSplitRoute,
  legacyContentRoute,
  notFoundRoute,
} from '@app/routes/routes';
import { createAppSplitRouterMiddleware } from '@components/app/split-layout/split-router/app-middleware';
import { createRoot } from 'solid-js';
import { afterEach, expect, it } from 'vitest';
import type { CrmRecordTarget } from './core/record';
import type { CrmContactMention } from './mention-record';

const companyId = '01a1212c-74e5-79bd-8767-0d4943d55b16';
const contactId = '01a1212c-74e5-79bd-8767-0d4943d55b17';

const RECORDS: Record<string, CrmRecordTarget> = {
  'rowan@example.com': { type: 'contact', id: contactId },
  '@example.com': { type: 'company', id: companyId },
};

const routes: SplitRoutes = {
  definitions: [
    baseRoute,
    {
      ...appRoute,
      children: [
        homeSplitRoute,
        { ...companiesRoute, children: [crmRecordRoute] },
        legacyContentRoute,
        notFoundRoute,
      ],
    },
  ],
  defaultRoute: () => ({ matches: [{ id: baseRoute.id, params: {} }] }),
};

let cleanup: (() => void) | undefined;

afterEach(() => {
  cleanup?.();
  cleanup = undefined;
});

function openApp(url: string, touch = false) {
  const lookups: CrmContactMention[] = [];
  const history = createMemoryHistory(url);
  const testPolicy = createTestPolicy();
  const router = createRoot((dispose) => {
    const created = createSplitRouter({
      routes,
      history,
      paneStore: createMemoryPaneStore(),
      policy: testPolicy.policy,
      middleware: createAppSplitRouterMiddleware({
        isTouchDevice: () => touch,
        findCrmRecordByAddress: async (mention) => {
          lookups.push(mention);
          return RECORDS[mention.contactId];
        },
      }),
    });
    cleanup = () => {
      created.dispose();
      dispose();
    };
    return created;
  });
  const pane = (index: number) => router.panes()[index]!;
  return {
    router,
    lookups,
    activated: testPolicy.activated,
    pane,
    url: () => {
      const location = history.read();
      return `${location.path}${location.search ?? ''}`;
    },
    path: () => history.read().path,
  };
}

it.each([
  [
    '/contact/rowan@example.com',
    `/companies/contact/${contactId}?s0.crm.tab=people`,
  ],
  ['/companies/contact/rowan@example.com', `/companies/contact/${contactId}`],
  ['/company/@example.com', `/companies/company/${companyId}`],
  ['/companies/company/@example.com', `/companies/company/${companyId}`],
])('opens %s at the record id', async (link, opened) => {
  const app = openApp(link);
  await app.router.settled();

  expect(app.url()).toBe(opened);
});

it.each([
  ['/contact/rowan@example.com', `/contact/${contactId}`],
  ['/companies/contact/rowan@example.com', `/contact/${contactId}`],
  ['/company/@example.com', `/company/${companyId}`],
])(
  'opens %s on its own page at the record id on touch',
  async (link, opened) => {
    const app = openApp(link, true);
    await app.router.settled();

    expect(app.url()).toBe(opened);
  }
);

it('leaves no entry at the address, so Back returns to where the link was followed', async () => {
  const app = openApp('/companies');
  await app.router.settled();

  await app.router.navigatePane(app.pane(0), '/contact/rowan@example.com');
  expect(app.url()).toBe(`/companies/contact/${contactId}?s0.crm.tab=people`);

  await app.router.navigatePane(app.pane(0), -1);
  expect(app.url()).toBe('/companies');
  await app.router.navigatePane(app.pane(0), 1);
  expect(app.url()).toBe(`/companies/contact/${contactId}?s0.crm.tab=people`);
});

it('stays put when the CRM has no record at the address', async () => {
  const app = openApp('/companies');
  await app.router.settled();

  const result = await app.router.navigatePane(
    app.pane(0),
    '/contact/nobody@example.com'
  );

  expect(result.status).toBe('cancelled');
  expect(app.url()).toBe('/companies');
  expect(app.lookups).toEqual([
    { contactId: 'nobody@example.com', emailOrDomain: '', isCompany: false },
  ]);
});

it.each(['/contact/rowan@example.com', '/companies/contact/rowan@example.com'])(
  'brings up the split already showing the record for %s',
  async (link) => {
    const both = `/companies/company/${companyId}/~/companies/contact/${contactId}`;
    const app = openApp(both);
    await app.router.settled();

    await app.router.navigatePane(app.pane(0), link);

    expect(app.activated).toEqual([app.pane(1)]);
    expect(app.path()).toBe(both);
  }
);

it('brings up the split already showing the record when the link opens a new split', async () => {
  const both = `/companies/company/${companyId}/~/companies/contact/${contactId}`;
  const app = openApp(both);
  await app.router.settled();

  await app.router.open('/contact/rowan@example.com', {
    newPane: true,
    source: app.pane(0),
  });

  expect(app.router.panes()).toHaveLength(2);
  expect(app.activated).toEqual([app.pane(1)]);
  expect(app.path()).toBe(both);
});

it('opens a new split at the record id', async () => {
  const app = openApp('/companies');
  await app.router.settled();

  await app.router.open('/contact/rowan@example.com', {
    newPane: true,
    source: app.pane(0),
  });

  expect(app.url()).toBe(
    `/companies/~/companies/contact/${contactId}?s1.crm.tab=people`
  );
});

it('opens no split when the CRM has no record at the address', async () => {
  const app = openApp('/companies');
  await app.router.settled();

  await app.router.open('/contact/nobody@example.com', {
    newPane: true,
    source: app.pane(0),
  });

  expect(app.router.panes()).toHaveLength(1);
  expect(app.url()).toBe('/companies');
});

it.each([`/contact/${contactId}`, '/companies/contact/rowan'])(
  'looks nothing up for %s',
  async (link) => {
    const app = openApp(link);
    await app.router.settled();

    expect(app.lookups).toEqual([]);
  }
);
