import {
  createRoutesManifest,
  decodePane,
  type Entry,
  type NavigationCause,
  type SerializedSearchParams,
  type SplitRoutes,
  type SplitSearchState,
} from '@app/lib/split-router';
import { paneRoute } from '@app/routes/app-route';
import {
  appRoute,
  companiesRoute,
  crmItemRoute,
  crmPipelineItemRoute,
  crmPipelineRecordFileItemRoute,
  crmPipelineRecordItemRoute,
  crmPipelineRecordRoute,
  crmPipelineRetiredDatabaseRoute,
  crmPipelineRetiredRecordDatabasesRoute,
  crmPipelineRoute,
  crmRecordFileItemRoute,
  crmRecordItemRoute,
  crmRecordRoute,
  crmRetiredDatabaseRoute,
  crmRetiredRecordDatabasesRoute,
  legacyContentRoute,
  notFoundRoute,
  taskDetailRoute,
} from '@app/routes/routes';
import { createAppSplitRouterMiddleware } from '@components/app/split-layout/split-router/app-middleware';
import { createMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { describe, expect, it, vi } from 'vitest';
import { pipelineTab } from './core/navigation';
import type { CrmViewConfig } from './core/saved-view';
import { crmRecordItemParams, crmSearchCodec } from './crm-route';
import { encodeCrmViewParam } from './queries/saved-view-codec';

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

const pipelineId = '01a1212c-74e5-79bd-8767-0d4943d55b15';
const companyId = '01a1212c-74e5-79bd-8767-0d4943d55b16';
const contactId = '01a1212c-74e5-79bd-8767-0d4943d55b17';
const routes = createRoutesManifest({
  definitions: [
    {
      ...appRoute,
      children: [
        {
          ...companiesRoute,
          children: [
            {
              ...crmPipelineRoute,
              children: [
                crmPipelineItemRoute,
                crmPipelineRecordRoute,
                crmPipelineRecordItemRoute,
                crmPipelineRecordFileItemRoute,
                crmPipelineRetiredDatabaseRoute,
                crmPipelineRetiredRecordDatabasesRoute,
              ],
            },
            crmItemRoute,
            crmRecordRoute,
            crmRecordItemRoute,
            crmRecordFileItemRoute,
            crmRetiredDatabaseRoute,
            crmRetiredRecordDatabasesRoute,
          ],
        },
        legacyContentRoute,
        notFoundRoute,
      ],
    },
  ],
  defaultRoute: () => paneRoute({ id: companiesRoute.id, params: {} }),
} satisfies SplitRoutes);
const resolveMention = createMacroMentionLinkResolver(routes);

const appUrl = (path: string) => `${window.location.origin}/app${path}`;
const crmViewLink = (view: CrmViewConfig) =>
  appUrl(`/companies?crmView=${encodeCrmViewParam(view)}`);

const leafOf = (path: string) => {
  const route = decodePane(routes, path.split('/').filter(Boolean));
  const leaf = route?.matches.at(-1);
  return leaf && { id: leaf.id, params: leaf.params };
};

describe('crm tab search params', () => {
  it.each([
    'active',
    'people',
    'tasks',
    'email',
    'notes',
    'calls',
    'hidden',
    pipelineTab(pipelineId),
    'list:favorites',
  ])('keeps the %s tab through the URL', (tab) => {
    const params = crmSearchCodec.serialize({ tab });
    if (tab === 'active') {
      expect(params).toBeUndefined();
    } else {
      expect(params).toEqual({ tab: [tab] });
    }
    expect(crmSearchCodec.parse(params)).toEqual({
      value: { tab },
      valid: true,
    });
  });
});

describe('record and pipeline URLs', () => {
  it('matches a record opened from a Customers list', () => {
    expect(leafOf(`companies/company/${companyId}`)).toEqual({
      id: crmRecordRoute.id,
      params: { recordType: 'company', recordId: companyId },
    });
    expect(leafOf(`companies/contact/${contactId}/emails`)).toEqual({
      id: crmRecordRoute.id,
      params: {
        recordType: 'contact',
        recordId: contactId,
        section: 'emails',
      },
    });
  });

  it('matches a pipeline and a record opened from it', () => {
    expect(leafOf(`companies/pipeline/${pipelineId}`)).toEqual({
      id: crmPipelineRoute.id,
      params: { pipelineId },
    });
    expect(
      leafOf(`companies/pipeline/${pipelineId}/company/${companyId}/team`)
    ).toEqual({
      id: crmPipelineRecordRoute.id,
      params: {
        recordType: 'company',
        recordId: companyId,
        section: 'team',
      },
    });
  });

  it.each([
    `companies/deal/${companyId}`,
    `companies/company/${companyId}/garbage`,
  ])('does not match %s as a record', (path) => {
    const leaf = leafOf(path);
    expect(leaf?.id).not.toBe(crmRecordRoute.id);
  });

  it.each([
    [`/companies/company/${companyId}`, 'company', companyId],
    [`/companies/contact/${contactId}/emails`, 'contact', contactId],
    [
      `/companies/pipeline/${pipelineId}/company/${companyId}`,
      'company',
      companyId,
    ],
  ])('pastes %s as a mention of the record', (path, block, id) => {
    expect(resolveMention(appUrl(path))).toEqual({ id, block, params: {} });
  });

  it('pastes a pipeline URL as a mention of the pipeline', () => {
    expect(resolveMention(appUrl(`/companies/pipeline/${pipelineId}`))).toEqual(
      { id: pipelineId, block: 'pipeline', params: {} }
    );
  });
});

describe('CRM item URLs', () => {
  const itemId = '01a1212c-74e5-79bd-8767-0d4943d55b18';

  it('claims a CRM task as the same document shown by the Tasks view', () => {
    expect(
      crmItemRoute.claim?.({
        itemType: 'document',
        itemId,
        itemFileType: 'md',
        itemSubType: 'task',
      })
    ).toEqual(taskDetailRoute.claim?.({ taskId: itemId }));
  });
  it.each([
    ['tasks', 'document', 'md', 'task', 'task'],
    ['emails', 'email', undefined, undefined, 'email'],
    ['calls', 'call', undefined, undefined, 'call'],
  ])(
    'decodes a %s record item and references the item, not the record',
    (section, itemType, itemFileType, itemSubType, block) => {
      const path = `/companies/contact/${contactId}/${section}/${itemId}`;
      expect(leafOf(path.slice(1))).toEqual({
        id: crmRecordItemRoute.id,
        params: {
          recordType: 'contact',
          recordId: contactId,
          section,
          itemId,
          itemType,
          ...(itemFileType ? { itemFileType } : {}),
          ...(itemSubType ? { itemSubType } : {}),
        },
      });
      expect(resolveMention(appUrl(path))).toEqual({
        id: itemId,
        block,
        params: {},
      });
    }
  );

  it('treats a document link without a file type as an unknown file, not a note', () => {
    expect(crmItemRoute.claim?.({ itemType: 'document', itemId })).toEqual({
      namespace: 'block',
      id: `unknown:${itemId}`,
    });
    expect(resolveMention(appUrl(`/companies/document/${itemId}`))).toEqual({
      id: itemId,
      block: 'unknown',
      params: {},
    });
  });

  it('claims a compact task as the same document as its generic and Tasks URLs', () => {
    const decoded = crmRecordItemParams.safeParse(
      leafOf(`companies/company/${companyId}/tasks/${itemId}`)?.params
    );
    expect(decoded.success).toBe(true);
    if (!decoded.success) throw new Error('Expected a compact task');
    expect(crmRecordItemRoute.claim?.(decoded.data)).toEqual(
      taskDetailRoute.claim?.({ taskId: itemId })
    );
    expect(crmRecordItemRoute.claim?.(decoded.data)).toEqual(
      crmItemRoute.claim?.({
        itemType: 'document',
        itemId,
        itemFileType: 'md',
        itemSubType: 'task',
      })
    );
  });

  it('decodes a pipeline record item and mentions the selected call', () => {
    const path = `/companies/pipeline/${pipelineId}/company/${companyId}/calls/${itemId}`;
    expect(leafOf(path.slice(1))).toEqual({
      id: crmPipelineRecordItemRoute.id,
      params: {
        recordType: 'company',
        recordId: companyId,
        section: 'calls',
        itemId,
        itemType: 'call',
      },
    });
    expect(resolveMention(appUrl(path))).toEqual({
      id: itemId,
      block: 'call',
      params: {},
    });
  });

  it.each([
    [`companies/company/${companyId}`, crmRecordFileItemRoute.id],
    [
      `companies/pipeline/${pipelineId}/company/${companyId}`,
      crmPipelineRecordFileItemRoute.id,
    ],
  ])('decodes an email opened from the Overview of %s', (source, id) => {
    const path = `/${source}/email/${itemId}`;
    expect(leafOf(path.slice(1))).toEqual({
      id,
      params: {
        recordType: 'company',
        recordId: companyId,
        itemType: 'email',
        itemId,
      },
    });
    expect(resolveMention(appUrl(path))).toEqual({
      id: itemId,
      block: 'email',
      params: {},
    });
  });

  it.each([
    [
      `team/document/${itemId}/md/task`,
      'team',
      { itemType: 'document', itemFileType: 'md', itemSubType: 'task' },
      'task',
    ],
    [`team/email/${itemId}`, 'team', { itemType: 'email' }, 'email'],
    [
      `emails/document/${itemId}/md/task`,
      'emails',
      { itemType: 'document', itemFileType: 'md', itemSubType: 'task' },
      'task',
    ],
    [
      `tasks/document/${itemId}/md`,
      'tasks',
      { itemType: 'document', itemFileType: 'md' },
      'md',
    ],
    [`calls/email/${itemId}`, 'calls', { itemType: 'email' }, 'email'],
  ])(
    'decodes a reference opened on another tab with its type: %s',
    (item, section, typed, block) => {
      const path = `/companies/company/${companyId}/${item}`;
      expect(leafOf(path.slice(1))).toEqual({
        id: crmRecordFileItemRoute.id,
        params: {
          recordType: 'company',
          recordId: companyId,
          section,
          itemId,
          ...typed,
        },
      });
      expect(resolveMention(appUrl(path))).toEqual({
        id: itemId,
        block,
        params: {},
      });
    }
  );

  it.each([
    [`document/${itemId}/md/task`, 'task'],
    [`document/${itemId}/md`, 'md'],
    [`document/${itemId}/pdf`, 'pdf'],
  ])(
    'references a Files item with its document metadata: %s',
    (item, block) => {
      expect(
        resolveMention(appUrl(`/companies/company/${companyId}/files/${item}`))
      ).toEqual({ id: itemId, block, params: {} });
    }
  );

  it.each([
    ['companies', crmItemRoute.id],
    [`companies/pipeline/${pipelineId}`, crmPipelineItemRoute.id],
  ])('retains the workspace source of %s', (source, id) => {
    expect(leafOf(`${source}/email/${itemId}`)).toEqual({
      id,
      params: { itemType: 'email', itemId },
    });
  });

  it.each([
    [
      `companies/company/${companyId}`,
      crmRecordFileItemRoute.id,
      'company',
      companyId,
      undefined,
    ],
    [
      `companies/company/${companyId}/files`,
      crmRecordFileItemRoute.id,
      'company',
      companyId,
      'files',
    ],
    [
      `companies/pipeline/${pipelineId}/contact/${contactId}`,
      crmPipelineRecordFileItemRoute.id,
      'contact',
      contactId,
      undefined,
    ],
    [
      `companies/pipeline/${pipelineId}/contact/${contactId}/files`,
      crmPipelineRecordFileItemRoute.id,
      'contact',
      contactId,
      'files',
    ],
  ])(
    'retains the Files/Notes source of %s',
    (source, id, recordType, recordId, section) => {
      expect(leafOf(`${source}/document/${itemId}/md`)).toEqual({
        id,
        params: {
          recordType,
          recordId,
          ...(section ? { section } : {}),
          itemType: 'document',
          itemId,
          itemFileType: 'md',
        },
      });
    }
  );

  it.each([
    `companies/company/${companyId}/tasks/document/${itemId}/md/task`,
    `companies/contact/${contactId}/emails/email/${itemId}`,
    `companies/company/${companyId}/calls/call/${itemId}`,
    `companies/pipeline/${pipelineId}/contact/${contactId}/tasks/document/${itemId}/md/task`,
    `companies/pipeline/${pipelineId}/company/${companyId}/emails/email/${itemId}`,
  ])('rejects obsolete typed record item URLs: %s', (path) => {
    expect(leafOf(path)?.id).toBe(notFoundRoute.id);
    expect(resolveMention(appUrl(`/${path}`))).toBeUndefined();
  });
});

describe('pipeline links', () => {
  it('pastes a copied pipeline link as a mention of the pipeline', () => {
    expect(
      resolveMention(
        crmViewLink({ kind: 'crm', activeTab: pipelineTab(pipelineId) })
      )
    ).toEqual({ id: pipelineId, block: 'pipeline', params: {} });
  });

  it.each(['s0.crm.tab', 'crm.tab'])(
    'pastes a Customers link with %s as a mention of the pipeline',
    (key) => {
      expect(
        resolveMention(appUrl(`/companies?${key}=${pipelineTab(pipelineId)}`))
      ).toEqual({ id: pipelineId, block: 'pipeline', params: {} });
    }
  );

  it.each([
    crmViewLink({ kind: 'crm', activeTab: 'active' }),
    crmViewLink({ kind: 'crm', activeTab: 'list:favorites' }),
    crmViewLink({ kind: 'crm', activeTab: pipelineTab('not-a-uuid') }),
    appUrl('/companies?crmView=garbage'),
    appUrl('/companies'),
    appUrl('/companies?s0.crm.tab=people'),
    appUrl(`/companies?s0.crm.tab=${pipelineTab('not-a-uuid')}`),
    appUrl(
      `/companies?crmView=${encodeCrmViewParam({ kind: 'crm', activeTab: 'active' })}&s0.crm.tab=${pipelineTab(pipelineId)}`
    ),
  ])('leaves other Customers links as links: %s', (url) => {
    expect(resolveMention(url)).toBeUndefined();
  });
});

const legacyEntry = (type: string, id: string): Entry => ({
  id: 'entry',
  location: {
    route: paneRoute({ id: legacyContentRoute.id, params: { type, id } }),
  },
});

const recordEntry = (
  recordType: 'company' | 'contact',
  recordId: string,
  pipelineId?: string,
  section?: string
): Entry => {
  const params = section
    ? { recordType, recordId, section }
    : { recordType, recordId };
  return {
    id: 'entry',
    location: {
      route: pipelineId
        ? paneRoute(
            { id: companiesRoute.id, params: {} },
            { id: crmPipelineRoute.id, params: { pipelineId } },
            { id: crmPipelineRecordRoute.id, params }
          )
        : paneRoute(
            { id: companiesRoute.id, params: {} },
            { id: crmRecordRoute.id, params }
          ),
    },
  };
};

describe('legacy CRM URLs', () => {
  const run = (
    to: Entry,
    options: {
      touch?: boolean;
      cause?: NavigationCause;
      externalSearch?: string;
      path?: string;
    } = {}
  ) => {
    const middleware = createAppSplitRouterMiddleware({
      isTouchDevice: () => options.touch ?? false,
    });
    for (const handler of middleware) {
      const result = handler({
        routes,
        from: undefined,
        to,
        path: options.path ?? '',
        cause: options.cause ?? 'navigate',
        externalSearch: options.externalSearch,
        signal: new AbortController().signal,
        redirect: (path) => ({ type: 'redirect', to: path }),
        cancel: () => ({ type: 'cancel' }),
      });
      if (result instanceof Promise) throw new Error('Unexpected async');
      if (result) return result;
    }
    return undefined;
  };
  const customers = (search?: SplitSearchState): Entry => ({
    id: 'entry',
    location: {
      route: paneRoute({ id: companiesRoute.id, params: {} }),
      search,
    },
  });
  const pipelinePath = `/companies/pipeline/${pipelineId}`;

  it.each([false, true])(
    'opens a pipeline block in Customers, on that pipeline (touch: %s)',
    (touch) => {
      const to: Entry = {
        id: 'entry',
        location: {
          route: paneRoute({
            id: legacyContentRoute.id,
            params: { type: 'pipeline', id: pipelineId },
          }),
        },
      };
      expect(run(to, { touch })).toEqual({
        type: 'redirect',
        to: pipelinePath,
      });
    }
  );

  it.each<SerializedSearchParams>([
    { tab: [pipelineTab(pipelineId)] },
    { tab: [pipelineTab(pipelineId)], pipeline: [pipelineId], seek: ['x'] },
    { pipeline: [pipelineId], seek: ['x'] },
  ])('moves the Customers pipeline search %o to its route', (crm) => {
    expect(run(customers({ crm }))).toEqual({
      type: 'redirect',
      to: pipelinePath,
    });
  });

  it('moves a shared pipeline view link to its route on entry', () => {
    const externalSearch = `crmView=${encodeCrmViewParam({
      kind: 'crm',
      activeTab: pipelineTab(pipelineId),
    })}`;
    expect(run(customers(), { cause: 'external', externalSearch })).toEqual({
      type: 'redirect',
      to: pipelinePath,
    });
    // Later navigation inside Customers keeps its own tab.
    expect(run(customers(), { externalSearch })).toBeUndefined();
  });

  it('leaves other Customers lists and records in place', () => {
    expect(run(customers({ crm: { tab: ['people'] } }))).toBeUndefined();
    expect(
      run({
        id: 'entry',
        location: {
          route: paneRoute(
            { id: companiesRoute.id, params: {} },
            {
              id: crmRecordRoute.id,
              params: { recordType: 'company', recordId: companyId },
            }
          ),
          search: { crm: { tab: ['people'] } },
        },
      })
    ).toBeUndefined();
  });

  it('opens company and contact links in Customers on desktop', () => {
    expect(run(legacyEntry('company', companyId))).toEqual({
      type: 'redirect',
      to: `/companies/company/${companyId}`,
    });
    // A contact opens from People.
    expect(run(legacyEntry('contact', contactId))).toEqual({
      type: 'redirect',
      to: `/companies/contact/${contactId}?s0.crm.tab=people`,
    });
  });

  it('keeps the Discussion message an in-app contact open carries', () => {
    const entry = legacyEntry('contact', contactId);
    const result = run({
      ...entry,
      location: {
        ...entry.location,
        search: { 'crm-record': { commentId: ['message'], seek: ['s'] } },
      },
    });
    if (result?.type !== 'redirect') throw new Error('Expected a redirect');
    const url = new URL(result.to, window.location.origin);
    expect(url.pathname).toBe(`/companies/contact/${contactId}`);
    expect(url.searchParams.get('s0.crm.tab')).toBe('people');
    expect(url.searchParams.get('s0.crm-record.commentId')).toBe('message');
    expect(url.searchParams.get('s0.crm-record.seek')).toBe('s');
  });

  it('keeps company and contact links on their own pages on touch', () => {
    expect(run(legacyEntry('company', companyId), { touch: true })).toBe(
      undefined
    );
    expect(run(legacyEntry('contact', contactId), { touch: true })).toBe(
      undefined
    );
  });

  it('shows Customers record URLs on their own pages on touch', () => {
    expect(run(recordEntry('company', companyId), { touch: true })).toEqual({
      type: 'redirect',
      to: `/company/${companyId}`,
    });
    expect(
      run(recordEntry('contact', contactId, pipelineId), { touch: true })
    ).toEqual({ type: 'redirect', to: `/contact/${contactId}` });
    expect(run(recordEntry('company', companyId))).toBeUndefined();
  });

  it('opens a Customers record tab link on that section of the record page on touch', () => {
    for (const [type, id, section, pipeline] of [
      ['company', companyId, 'team', undefined],
      ['contact', contactId, 'tasks', undefined],
      ['contact', contactId, 'emails', pipelineId],
    ] as const) {
      const result = run(recordEntry(type, id, pipeline, section), {
        touch: true,
      });
      if (result?.type !== 'redirect') throw new Error('Expected a redirect');
      const url = new URL(result.to, window.location.origin);
      expect(url.pathname).toBe(`/${type}/${id}`);
      expect(url.searchParams.get('s0.crm-section.section')).toBe(section);
    }
  });

  it('keeps the Discussion message a touch record tab link carries', () => {
    const entry = recordEntry('company', companyId, undefined, 'team');
    const result = run(
      {
        ...entry,
        location: {
          ...entry.location,
          search: { 'crm-record': { commentId: ['message'], seek: ['s'] } },
        },
      },
      { touch: true }
    );
    if (result?.type !== 'redirect') throw new Error('Expected a redirect');
    const url = new URL(result.to, window.location.origin);
    expect(url.pathname).toBe(`/company/${companyId}`);
    expect(url.searchParams.get('s0.crm-section.section')).toBe('team');
    expect(url.searchParams.get('s0.crm-record.commentId')).toBe('message');
  });

  it('keeps a record item link inside Customers on touch instead of dropping the item', () => {
    const entry: Entry = {
      id: 'entry',
      location: {
        route: paneRoute(
          { id: companiesRoute.id, params: {} },
          {
            id: crmRecordItemRoute.id,
            params: {
              recordType: 'company',
              recordId: companyId,
              section: 'emails',
              itemType: 'email',
              itemId: 'thread-1',
            },
          }
        ),
      },
    };
    expect(run(entry, { touch: true })).toBeUndefined();
  });

  it('carries a linked Discussion message into the record on entry', () => {
    const path = `/companies/company/${companyId}`;
    const result = run(recordEntry('company', companyId), {
      cause: 'external',
      externalSearch: 'comment_id=message',
      path,
    });
    if (result?.type !== 'redirect') throw new Error('Expected a redirect');
    const url = new URL(result.to, window.location.origin);
    expect(url.pathname).toBe(path);
    expect(url.searchParams.get('s0.crm-record.commentId')).toBe('message');
  });
});

describe('retired Databases links', () => {
  const itemId = '01a1212c-74e5-79bd-8767-0d4943d55b18';
  const redirectOf = (path: string) => {
    const route = decodePane(routes, path.split('/').filter(Boolean));
    if (!route) throw new Error(`${path} does not decode`);
    const to: Entry = { id: 'entry', location: { route } };
    for (const handler of createAppSplitRouterMiddleware({
      isTouchDevice: () => true,
    })) {
      const result = handler({
        routes,
        from: undefined,
        to,
        path,
        cause: 'initial',
        signal: new AbortController().signal,
        redirect: (destination) => ({ type: 'redirect', to: destination }),
        cancel: () => ({ type: 'cancel' }),
      });
      if (result) return result;
    }
    return undefined;
  };

  it.each([
    [
      `/companies/company/${companyId}/databases`,
      `/companies/company/${companyId}`,
    ],
    [
      `/companies/contact/${contactId}/databases`,
      `/companies/contact/${contactId}`,
    ],
    [
      `/companies/pipeline/${pipelineId}/company/${companyId}/databases`,
      `/companies/pipeline/${pipelineId}/company/${companyId}`,
    ],
    [
      `/companies/contact/${contactId}/databases/${itemId}`,
      `/database/${itemId}`,
    ],
    [
      `/companies/pipeline/${pipelineId}/contact/${contactId}/databases/${itemId}`,
      `/database/${itemId}`,
    ],
    [`/companies/database/${itemId}`, `/database/${itemId}`],
    [
      `/companies/pipeline/${pipelineId}/database/${itemId}`,
      `/database/${itemId}`,
    ],
  ])('sends %s to %s', (path, destination) => {
    expect(redirectOf(path)).toEqual({ type: 'redirect', to: destination });
  });

  it('keeps pasted links as mentions of what they open', () => {
    expect(
      resolveMention(appUrl(`/companies/company/${companyId}/databases`))
    ).toEqual({ id: companyId, block: 'company', params: {} });
    expect(resolveMention(appUrl(`/companies/database/${itemId}`))).toEqual({
      id: itemId,
      block: 'database',
      params: {},
    });
  });
});
