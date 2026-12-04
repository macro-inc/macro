import {
  DATABASE_LINK_PARAMS,
  databaseDetailSearch,
} from '@app/features/block-database/database-route';
import { getPreferredCalendarPeriodView } from '@app/features/calendar/calendar-preferences';
import {
  CALENDAR_ROUTE_ID,
  CALENDAR_SEARCH_NAMESPACE,
  calendarPath,
} from '@app/features/calendar-view/calendar-url';
import { CALENDAR_VIEW_ID } from '@app/features/calendar-view/types';
import { channelsSearch } from '@app/features/channels-view/channels-route';
import { crmRecordSectionSearch } from '@app/features/crm/crm-record-block';
import {
  crmPeopleSearch,
  crmRecordSearch,
  isCrmRetiredDatabasesRoute,
  legacyCrmPipelineId,
  retiredCrmDatabasesPath,
} from '@app/features/crm/crm-route';
import {
  type CrmContactMention,
  crmMentionAddress,
} from '@app/features/crm/mention-record';
import {
  driveDocumentFromContent,
  drivePath,
} from '@app/features/drive-view/primitives/drive-route';
import { driveSearch } from '@app/features/drive-view/primitives/drive-search';
import { composeDraftSearch } from '@app/features/email-compose/compose-route-draft';
import { URL_PARAMS as EMAIL_URL_PARAMS } from '@app/features/email-thread/core/location';
import { EMAIL_DETAIL_SEARCH_NAMESPACE } from '@app/features/email-view/email-route';
import {
  formatPanePath,
  replacePaneSearchParams,
  routeParams,
  type SerializedSearchParams,
  type SplitRouteMatch,
  type SplitRouterMiddleware,
  type SplitRouterMiddlewareContext,
  type SplitRouterMiddlewareResult,
  type SplitRouteState,
} from '@app/lib/split-router';
import { recordNavigationBreadcrumb } from '@app/observability/navigation-breadcrumb';
import { paneRootMatch } from '@app/routes/app-route';
import { URL_PARAMS as CALL_URL_PARAMS } from '@block-call/constants';
import { URL_PARAMS as CHANNEL_URL_PARAMS } from '@block-channel/constants';
import { URL_PARAMS as MD_URL_PARAMS } from '@block-md/constants';
import { URL_PARAMS as PDF_URL_PARAMS } from '@block-pdf/constants';
import { openInNewTabMiddleware } from '@components/app/tab-layout/open-in-tab-middleware';
import { COMMENT_LINK_PARAM } from '@core/messages/comment-link';
import { match } from 'ts-pattern';
import { decodeLegacyPair } from './legacy-route';

type AppMiddlewareState = {
  isTouchDevice: () => boolean;
  /** Phone layout; defaults to touch, which shows one pane. */
  isMobile?: () => boolean;
  /** The CRM record a link names by address; none once the reader is told why. */
  findCrmRecordByAddress?: (
    mention: CrmContactMention,
    signal: AbortSignal
  ) => Promise<{ id: string } | undefined>;
};

type AddressedCrmRecord = { param: string; mention: CrmContactMention };

function crmPipelinePath(pipelineId: string): string {
  return `/companies/pipeline/${encodeURIComponent(pipelineId)}`;
}

/** Customers showed a pipeline as a list tab before it had its own route. */
function redirectLegacyCrmPipeline({
  to,
  cause,
  externalSearch,
  redirect,
}: SplitRouterMiddlewareContext): SplitRouterMiddlewareResult | undefined {
  if (to.location.route.matches.at(-1)?.id !== 'view-companies') return;

  const pipelineId = legacyCrmPipelineId(
    to.location.search,
    cause === 'initial' || cause === 'external' ? externalSearch : undefined
  );
  if (!pipelineId) return;

  return redirect(crmPipelinePath(pipelineId));
}

/** Customers no longer lists databases; old links go to the record or database. */
function redirectRetiredCrmDatabases({
  to,
  redirect,
}: SplitRouterMiddlewareContext): SplitRouterMiddlewareResult | undefined {
  const route = to.location.route;
  const leaf = route.matches.at(-1)?.id;
  if (!leaf || !isCrmRetiredDatabasesRoute(leaf)) return;

  const destination = retiredCrmDatabasesPath(routeParams(route));
  return destination ? redirect(destination) : undefined;
}

function addressedCrmRecord(
  type: unknown,
  id: unknown,
  param: string
): AddressedCrmRecord | undefined {
  if (type !== 'company' && type !== 'contact') return;
  if (typeof id !== 'string') return;
  const mention = {
    contactId: id,
    emailOrDomain: '',
    isCompany: type === 'company',
  };
  return crmMentionAddress(mention) ? { param, mention } : undefined;
}

/** A record page, or a record in Customers, named by an address instead of its id. */
function addressedCrmRecordOf(
  route: SplitRouteState
): AddressedCrmRecord | undefined {
  const rootId = paneRootMatch(route)?.id;
  const params = routeParams(route);
  if (rootId === 'legacy-content')
    return addressedCrmRecord(params.type, params.id, 'id');
  if (rootId === 'view-companies')
    return addressedCrmRecord(params.recordType, params.recordId, 'recordId');
}

function withRouteParam(
  route: SplitRouteState,
  param: string,
  value: string
): SplitRouteState {
  const replace = (match: SplitRouteMatch): SplitRouteMatch =>
    Object.hasOwn(match.params, param)
      ? { ...match, params: { ...match.params, [param]: value } }
      : match;
  const [first, ...rest] = route.matches;
  return { matches: [replace(first), ...rest.map(replace)] };
}

function sameAddressedRecord(
  a: AddressedCrmRecord,
  b: AddressedCrmRecord | undefined
): boolean {
  return (
    b?.mention.isCompany === a.mention.isCompany &&
    b.mention.contactId === a.mention.contactId
  );
}

async function redirectToCrmRecordId(
  { routes, to, cause, signal, redirect, cancel }: SplitRouterMiddlewareContext,
  addressed: AddressedCrmRecord,
  findRecord: NonNullable<AppMiddlewareState['findCrmRecordByAddress']>
): Promise<SplitRouterMiddlewareResult | undefined> {
  const record = await findRecord(addressed.mention, signal);
  if (record) {
    const route = withRouteParam(to.location.route, addressed.param, record.id);
    return redirect(formatPanePath(routes, route));
  }
  // A click opens nothing, as a chip does. Any other arrival still shows the
  // page, with the rest of the redirects applied.
  return cause === 'navigate' ? cancel() : undefined;
}

/**
 * Links from before contacts had CRM ids name a person by email and a company
 * by its @domain. They open the record at its id, so Copy link and Back use
 * it. Runs after the legacy redirects, so it sees the device's own route.
 */
function openCrmRecordByAddress(
  context: SplitRouterMiddlewareContext,
  findRecord: AppMiddlewareState['findCrmRecordByAddress']
): Promise<SplitRouterMiddlewareResult | undefined> | undefined {
  if (!findRecord || context.cause === 'search') return;
  const addressed = addressedCrmRecordOf(context.to.location.route);
  if (!addressed) return;
  // A pane already on this address (one nothing matched) moves within it
  // without asking again.
  const from =
    context.from && addressedCrmRecordOf(context.from.location.route);
  if (sameAddressedRecord(addressed, from)) return;
  return redirectToCrmRecordId(context, addressed, findRecord);
}

/** Upgrade legacy component and block URLs when supported. Drive's host
 * decides whether selections open inline using its measured pane width. */
function redirectLegacyRoutes(
  { routes, to, redirect }: SplitRouterMiddlewareContext,
  options: AppMiddlewareState
): SplitRouterMiddlewareResult | undefined {
  const route = to.location.route;
  const rootId = paneRootMatch(route)?.id;

  const isTouch = options.isTouchDevice();
  const isPhone = options.isMobile?.() ?? isTouch;

  // Touch shows records on their own pages, as the Customers lists open them,
  // on the section the link names.
  if (rootId === 'view-companies' && isTouch) {
    const { recordType, recordId, itemId, section } = routeParams(route);
    if (
      typeof recordType === 'string' &&
      typeof recordId === 'string' &&
      typeof itemId !== 'string'
    ) {
      const page = `/${recordType}/${encodeURIComponent(recordId)}`;
      if (typeof section !== 'string') return redirect(page);
      const query = new URLSearchParams();
      // An explicit query replaces the entry's search, so keep what it carries.
      replacePaneSearchParams(query, [
        {
          ...to.location.search,
          [crmRecordSectionSearch.namespace]: { section: [section] },
        },
      ]);
      return redirect(`${page}?${query}`);
    }
  }

  if (rootId === 'call-detail') {
    const { callId } = routeParams(route);
    if (typeof callId === 'string') {
      return redirect(`/calls/call/${encodeURIComponent(callId)}`);
    }
  }
  if (rootId === 'pr-detail') {
    const { foreignEntityId } = routeParams(route);
    if (typeof foreignEntityId === 'string') {
      return redirect(`/reviews/pr/${encodeURIComponent(foreignEntityId)}`);
    }
  }
  if (rootId !== 'legacy-content') return;

  const { type, id } = routeParams(route);

  if (typeof type !== 'string' || typeof id !== 'string') return;

  const content = decodeLegacyPair(type, id);
  if (!content) return;

  const path = match(content)
    .with({ type: 'component', id: 'documents' }, () => '/drive')
    .with({ type: 'component', id: 'settings' }, () => '/settings')
    .with({ type: 'component', id: CALENDAR_VIEW_ID }, () =>
      calendarPath(getPreferredCalendarPeriodView())
    )
    // A new email is written beside the Email list, as a selected thread is
    // read there; phones keep the full-screen composer.
    .with({ type: 'component', id: 'email-compose' }, () =>
      isPhone ? undefined : '/mail/new'
    )
    .with({ type: 'component' }, ({ id }) =>
      routes.byId.has(`view-${id}`) ? `/${id}` : undefined
    )
    // A pipeline opens in Customers, on touch too.
    .with({ type: 'pipeline' }, ({ id }) => crmPipelinePath(id))
    .when(
      () => isTouch,
      () => undefined
    )
    .with({ type: 'email' }, ({ id }) => `/mail/${encodeURIComponent(id)}`)
    .with(
      { type: 'channel' },
      ({ id }) => `/channels/${encodeURIComponent(id)}`
    )
    .with({ type: 'task' }, ({ id }) => `/tasks/${encodeURIComponent(id)}`)
    .with(
      { type: 'company' },
      ({ id }) => `/companies/company/${encodeURIComponent(id)}`
    )
    // A contact opens from People, whose list its breadcrumb returns to.
    .with({ type: 'contact' }, ({ id }) => {
      const query = new URLSearchParams();
      // An explicit query replaces the entry's search, so keep what it carries.
      replacePaneSearchParams(query, [
        { ...to.location.search, ...crmPeopleSearch },
      ]);
      return `/companies/contact/${encodeURIComponent(id)}?${query}`;
    })
    // Like a task, a project opens in Tasks, under its Projects tab.
    .with({ type: 'initiative' }, ({ id }) => {
      const query = new URLSearchParams();
      // An explicit query replaces the entry's search, so keep what it carries.
      replacePaneSearchParams(query, [
        { ...to.location.search, tasks: { tab: ['projects'] } },
      ]);
      return `/tasks/projects/${encodeURIComponent(id)}/overview?${query}`;
    })
    .otherwise((content) => {
      const document = driveDocumentFromContent(content);
      return document
        ? drivePath({ kind: 'tab', tab: 'owned' }, document)
        : undefined;
    });

  if (!path) return;

  return redirect(path);
}

/** On external entry, copy legacy detail query keys into the destination pane.
 * Keep repeated values and let explicit pane-local values take precedence. */
function migrateLegacySearch({
  to,
  path,
  cause,
  externalSearch,
  redirect,
}: SplitRouterMiddlewareContext): SplitRouterMiddlewareResult | undefined {
  if (cause !== 'initial' && cause !== 'external') return;

  if (!externalSearch) return;

  const leafId = to.location.route.matches.at(-1)?.id;
  const homeChannel =
    leafId === 'home-channel' ||
    (leafId === 'home-preview' &&
      routeParams(to.location.route).blockType === 'channel');
  const homeDocumentType =
    leafId === 'home-document'
      ? routeParams(to.location.route).documentType
      : leafId === 'home-preview'
        ? routeParams(to.location.route).blockType
        : undefined;
  const commentKey = (() => {
    switch (homeDocumentType) {
      case 'md':
      case 'task':
      case 'skill':
      case 'snippet':
      case 'spreadsheet':
        return MD_URL_PARAMS.commentId;
      case 'pdf':
        return PDF_URL_PARAMS.annotationId;
    }
  })();
  const homeDocumentMapping = commentKey
    ? {
        namespace: driveSearch.namespace,
        fields: [[commentKey, 'commentId']] as const,
      }
    : undefined;

  const mapping = match(leafId)
    .with('mail-thread', () => ({
      namespace: EMAIL_DETAIL_SEARCH_NAMESPACE,
      fields: [[EMAIL_URL_PARAMS.messageId, 'messageId']] as const,
    }))
    // A `component/email-compose?to=` link names its recipients.
    .with('mail-compose', () => ({
      namespace: composeDraftSearch.namespace,
      fields: [['to', 'to']] as const,
    }))
    .when(
      (id) => id === 'channels-channel' || homeChannel,
      () => ({
        namespace: channelsSearch.namespace,
        fields: [
          [CHANNEL_URL_PARAMS.message, 'messageId'],
          [CHANNEL_URL_PARAMS.thread, 'threadId'],
        ] as const,
      })
    )
    .when(
      (id) => id === 'home-document' || id === 'home-preview',
      () => homeDocumentMapping
    )
    .with('companies-record', () => ({
      namespace: crmRecordSearch.namespace,
      fields: [[COMMENT_LINK_PARAM, 'commentId']] as const,
    }))
    .with(CALENDAR_ROUTE_ID, () => ({
      namespace: CALENDAR_SEARCH_NAMESPACE,
      fields: [['eventId', 'eventId']] as const,
    }))
    // A database link (`?tableId=…&viewId=…`, what `webUrl()` on a table or
    // view hands out) names the table and view it opens on.
    .when(
      (id) =>
        (id === 'legacy-content' &&
          routeParams(to.location.route).type === 'database') ||
        ((id === 'drive-document' ||
          id === 'drive-folder-document' ||
          id === 'drive-tab-document') &&
          routeParams(to.location.route).documentType === 'database'),
      () => ({
        namespace: databaseDetailSearch.namespace,
        fields: DATABASE_LINK_PARAMS.map((key) => [key, key] as const),
      })
    )
    .with('call-detail', 'drive-call', 'calls-call', () => ({
      namespace: 'call-detail',
      fields: [
        [CALL_URL_PARAMS.transcriptId, 'transcriptId'],
        [CALL_URL_PARAMS.messageId, 'messageId'],
      ] as const,
    }))
    .otherwise(() => undefined);

  if (!mapping) return;

  const { namespace, fields } = mapping;

  const raw = new URLSearchParams(externalSearch);
  const current = to.location.search?.[namespace] ?? {};
  const additions: SerializedSearchParams = {};

  for (const [legacyKey, field] of fields) {
    // Explicit canonical values, including empty ones, take precedence.
    if (Object.hasOwn(current, field)) continue;

    const values = raw.getAll(legacyKey);

    if (values.length) additions[field] = values;
  }

  if (!Object.keys(additions).length) return;

  const search = {
    ...to.location.search,
    [namespace]: { ...current, ...additions },
  };

  const query = new URLSearchParams();

  // Middleware redirects describe one entry; the router assigns its pane index.
  replacePaneSearchParams(query, [search]);

  return redirect(`${path}?${query}`);
}

export function createAppSplitRouterMiddleware(
  state: AppMiddlewareState
): readonly SplitRouterMiddleware[] {
  return [
    // First: a cmd+click becomes a tab with the proposed entry as-is; legacy
    // redirects still run when that tab is activated.
    openInNewTabMiddleware,
    redirectRetiredCrmDatabases,
    (context) => redirectLegacyRoutes(context, state),
    (context) => openCrmRecordByAddress(context, state.findCrmRecordByAddress),
    redirectLegacyCrmPipeline,
    migrateLegacySearch,
    // Last, so it records the entry that remains after every redirect.
    recordNavigationBreadcrumb,
  ];
}
