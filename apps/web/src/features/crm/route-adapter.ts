import {
  createSearchParams,
  type Entry,
  routeParams,
  useNavigate,
  usePane,
  usePaneHistory,
  useParams,
  useRouteState,
  useSplitRouter,
} from '@app/lib/split-router';
import {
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
import {
  blockNameToDefaultFile,
  fileTypeToBlockName,
  fileTypeToResolvedBlockName,
} from '@core/constant/allBlocks';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { createEffect, on, untrack } from 'solid-js';
import type {
  CrmCommentTarget,
  CrmRecordNavigation,
  CrmRoute,
} from './context/workspace-context';
import {
  isModifiedOpenEvent,
  pipelineIdOfTab,
  pipelineTab,
} from './core/navigation';
import type { CrmRecordRef, CrmRecordSection } from './core/record';
import { useOpenMergedRecord } from './crm-merged-record';
import {
  type CrmItemParams,
  type CrmRecordParams,
  crmItemBlockType,
  crmRecordClaim,
  crmRecordSearch,
  crmRecordSearchCodec,
  crmSearch,
  crmSearchCodec,
  crmSectionListsItem,
} from './crm-route';

type CrmBranchParams = Partial<CrmRecordParams & CrmItemParams> & {
  pipelineId?: string;
};

const CRM_ITEM_ROUTES = {
  activity: { workspace: crmItemRoute, pipeline: crmPipelineItemRoute },
  listedInSection: {
    workspace: crmRecordItemRoute,
    pipeline: crmPipelineRecordItemRoute,
  },
  typed: {
    workspace: crmRecordFileItemRoute,
    pipeline: crmPipelineRecordFileItemRoute,
  },
};

/** The list tab an entry shows, or undefined for a record. */
function listTab(entry: Entry): string | undefined {
  const leaf = entry.location.route.matches.at(-1);
  if (leaf?.id === crmPipelineRoute.id) {
    const { pipelineId } = leaf.params;
    return typeof pipelineId === 'string' ? pipelineTab(pipelineId) : undefined;
  }
  if (leaf?.id !== companiesRoute.id) return;
  return crmSearchCodec.parse(entry.location.search?.[crmSearch.namespace])
    .value.tab;
}

function itemDestination(source: CrmBranchParams, item: CrmItemParams) {
  let kind: keyof typeof CRM_ITEM_ROUTES = 'activity';
  if (source.recordType && source.recordId)
    kind = crmSectionListsItem(source.section, item)
      ? 'listedInSection'
      : 'typed';
  const routes = CRM_ITEM_ROUTES[kind];
  return {
    route: source.pipelineId ? routes.pipeline : routes.workspace,
    params: {
      pipelineId: source.pipelineId,
      recordType: source.recordType,
      recordId: source.recordId,
      section: source.section,
      ...item,
    },
  };
}

/** The split showing the Customers route, which an opened item or record navigates. */
type CrmRoutePane = {
  captureEntryState(): void;
  activate(): void;
  focusShown?(): void;
};

/** The Customers location held by the pane's route. */
export function createCrmRoute(pane?: CrmRoutePane): CrmRoute {
  const [search] = createSearchParams(crmSearch);
  const [recordSearch] = createSearchParams(crmRecordSearch);
  const params = useParams<CrmBranchParams>();
  const router = useSplitRouter();
  const currentPane = usePane();
  const routeTrail = useRouteState(companiesRoute);
  const itemStates = Object.values(CRM_ITEM_ROUTES).flatMap((routes) => [
    useRouteState(routes.workspace),
    useRouteState(routes.pipeline),
  ]);
  const itemState = () => itemStates.find((state) => state())?.();
  const navigate = useNavigate();
  const history = usePaneHistory();

  const tab = () =>
    params.pipelineId ? pipelineTab(params.pipelineId) : search.tab;

  const shown = (): CrmRecordRef | undefined =>
    params.recordType && params.recordId
      ? { type: params.recordType, id: params.recordId, name: '' }
      : undefined;

  const records = (): readonly CrmRecordRef[] => {
    const record = shown();
    if (!record) return [];
    const trail = itemState()?.trail ?? routeTrail();
    const end = trail?.at(-1);
    if (trail && end?.type === record.type && end.id === record.id)
      return trail;
    return [record];
  };

  // Opening a record reuses and focuses a split already showing it, matching
  // entity lists and links; section changes and in-pane fallbacks stay here.
  const showRecord = (
    trail: readonly CrmRecordRef[],
    section: CrmRecordSection | undefined,
    showOptions?: {
      allowDuplicate?: boolean;
      replace?: boolean;
      userInitiated?: boolean;
      commentTarget?: CrmCommentTarget;
    }
  ) => {
    const record = trail.at(-1);
    if (!record) return;
    const allowDuplicate = showOptions?.allowDuplicate ?? false;
    const replace = showOptions?.replace ?? false;
    const userInitiated = showOptions?.userInitiated ?? false;
    const commentTarget = showOptions?.commentTarget;
    const current = shown();
    const sameRecord =
      current?.type === record.type && current.id === record.id;
    // Don't carry this split's Customers tab (e.g. People) onto another split
    // that already shows the record.
    const claim = crmRecordClaim({
      recordType: record.type,
      recordId: record.id,
    });
    const shownElsewhere =
      !allowDuplicate &&
      !sameRecord &&
      router.claims.holderOf(
        `${claim.namespace}:${claim.id}`,
        currentPane()
      ) !== undefined;
    if (userInitiated) {
      // Activate before navigating: when another split already shows the record,
      // the router brings that split up, and activating afterwards (the focus
      // the click moved here) would take it back.
      pane?.activate();
    }
    const recordParams = {
      recordType: record.type,
      recordId: record.id,
      section: section === 'overview' ? undefined : section,
    };
    // A message target belongs to the record it was asked for.
    const options = {
      allowDuplicate,
      replace,
      state: [...trail],
      search: {
        ...(shownElsewhere ? { [crmSearch.namespace]: undefined } : {}),
        [crmRecordSearch.namespace]: commentTarget
          ? crmRecordSearchCodec.serialize(commentTarget)
          : undefined,
      },
    };
    const pipelineId = params.pipelineId;
    const result = pipelineId
      ? navigate(
          {
            route: crmPipelineRecordRoute,
            params: { pipelineId, ...recordParams },
          },
          options
        )
      : navigate({ route: crmRecordRoute, params: recordParams }, options);
    fireAndForget(
      (async () => {
        const outcome = await result;
        if (userInitiated && outcome.status === 'activated') {
          pane?.focusShown?.();
        }
      })(),
      'crm'
    );
  };

  const openMerged = useOpenMergedRecord(
    (survivor) => {
      const before = records().slice(0, -1);
      // A trail that passed the record that stays goes back to it.
      const earlier = before.findIndex(
        (record) =>
          record.type === survivor.type &&
          record.id.toLowerCase() === survivor.id.toLowerCase()
      );
      // The merged record's tab and Discussion message are the one that
      // stays's; a new seek scrolls its Discussion to the message.
      const commentId = recordSearch.commentId;
      showRecord(
        earlier === -1
          ? [...before, { type: survivor.type, id: survivor.id, name: '' }]
          : before.slice(0, earlier + 1),
        params.section,
        {
          allowDuplicate: false,
          replace: true,
          commentTarget: commentId
            ? { commentId, seek: crypto.randomUUID() }
            : undefined,
        }
      );
    },
    () => recordSearch.commentId || undefined
  );

  // Only Overview holds the Discussion. A message request that finds the
  // record on another tab, as when another split's link or a Notifications
  // row hands it to this split, brings Overview up and keeps the request.
  createEffect(
    on(
      () =>
        recordSearch.commentId &&
        `${recordSearch.commentId}:${recordSearch.seek}`,
      (request) => {
        if (!request) return;
        const section = untrack(() => params.section);
        if (!section || section === 'overview' || !untrack(shown)) return;
        showRecord(untrack(records), undefined, {
          allowDuplicate: true,
          replace: true,
          commentTarget: {
            commentId: untrack(() => recordSearch.commentId),
            seek: untrack(() => recordSearch.seek),
          },
        });
      }
    )
  );

  const showList = (next: string, replace?: boolean) => {
    const pipelineId = pipelineIdOfTab(next);
    const options = {
      allowDuplicate: true,
      replace,
      search: {
        [crmSearch.namespace]: pipelineId
          ? undefined
          : crmSearchCodec.serialize({ tab: next }),
        [crmRecordSearch.namespace]: undefined,
      },
    };
    fireAndForget(
      pipelineId
        ? navigate({ route: crmPipelineRoute, params: { pipelineId } }, options)
        : navigate({ route: companiesRoute, params: {} }, options),
      'crm'
    );
  };

  const item = () => {
    if (!params.itemType || !params.itemId) return;
    const state = itemState();
    const current = {
      itemType: params.itemType,
      itemId: params.itemId,
      itemFileType: params.itemFileType,
      itemSubType: params.itemSubType,
    };
    return {
      ...current,
      name:
        state?.name ??
        blockNameToDefaultFile(fileTypeToBlockName(crmItemBlockType(current))),
    };
  };

  const openItem: CrmRecordNavigation['openItem'] = (entity, event) => {
    if (isModifiedOpenEvent(event)) return false;
    if (
      entity.type !== 'document' &&
      entity.type !== 'email' &&
      entity.type !== 'call'
    )
      return false;
    const itemParams: CrmItemParams = {
      itemType: entity.type,
      itemId: entity.id,
      ...(entity.type === 'document'
        ? {
            itemFileType: fileTypeToResolvedBlockName(entity.fileType),
            itemSubType: entity.subType?.type,
          }
        : {}),
    };
    pane?.captureEntryState();
    // Activate before navigating: when another split already shows the item,
    // the router brings that split up, and activating afterwards (the focus
    // the click moved here) would take it back.
    pane?.activate();
    const trail = records();
    const destination = itemDestination(params, itemParams);
    fireAndForget(
      Telemetry.span('crm.item.open', async (span) => {
        span.setAttr('entity.id', entity.id);
        span.setAttr('entity.type', entity.type);
        await navigate(destination, {
          state: {
            trail: trail.length ? [...trail] : undefined,
            name: entity.name,
          },
        });
      }),
      'crm'
    );
    return true;
  };

  const restoreItemSource = () => {
    const snapshot = history();
    if (!snapshot) return false;
    const currentRecord = shown();
    for (let index = snapshot.index - 1; index >= 0; index--) {
      const previous = snapshot.entries[index];
      const matches = previous.location.route.matches;
      if (!matches.some((match) => match.id === companiesRoute.id)) break;
      const previousParams = routeParams<CrmBranchParams>(
        previous.location.route
      );
      if (previousParams.itemId) continue;
      const sameSource = currentRecord
        ? previousParams.recordId === currentRecord.id &&
          previousParams.recordType === currentRecord.type &&
          previousParams.section === params.section &&
          (!params.pipelineId ||
            previousParams.pipelineId === params.pipelineId)
        : listTab(previous) === tab();
      if (!sameSource) break;
      fireAndForget(navigate(index - snapshot.index), 'crm');
      return true;
    }
    return false;
  };

  const closeItem = () => {
    if (!item() || restoreItemSource()) return;
    const trail = records();
    if (trail.length)
      showRecord(trail, params.section, { allowDuplicate: true });
    else showList(tab());
  };

  const close = () => {
    if (!shown()) return closeItem();
    const current = tab();
    // The list's own entry restores its scroll position.
    const snapshot = history();
    if (snapshot) {
      for (let index = snapshot.index - 1; index >= 0; index--) {
        const entry = snapshot.entries[index];
        const matches = entry.location.route.matches;
        if (!matches.some((match) => match.id === companiesRoute.id)) break;
        const entryTab = listTab(entry);
        if (entryTab === undefined) continue;
        if (entryTab !== current) break;
        fireAndForget(navigate(index - snapshot.index), 'crm');
        return;
      }
    }
    showList(current);
  };

  return {
    tab,
    setTab: (next, options) => showList(next, options?.replace),
    records,
    section: () => params.section,
    commentTarget: () =>
      shown() && recordSearch.commentId
        ? { commentId: recordSearch.commentId, seek: recordSearch.seek }
        : undefined,
    open: (trail) => showRecord(trail, undefined, { userInitiated: true }),
    openMerged,
    setSection: (section) =>
      showRecord(records(), section, { allowDuplicate: true }),
    item,
    openItem,
    closeItem,
    close,
  };
}
