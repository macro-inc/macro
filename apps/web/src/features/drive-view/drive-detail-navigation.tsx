import { entityDetailBlockType } from '@app/components/entity-detail/entity-detail-block-type';
import type {
  EntityDetailNavigationEntry,
  EntityDetailNavigationOptions,
  EntityDetailTarget,
} from '@app/components/entity-detail/entity-detail-target';
import { useInlinePreviewLayout } from '@app/components/view-shell/use-inline-preview-layout';
import { useNavigate, useParams, useRouteState } from '@app/lib/split-router';
import { driveSplitRoute } from '@app/routes/routes';
import { createPreviewSelectionGuard } from '@components/app/createPreviewSelectionGuard';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  type Accessor,
  createContext,
  createEffect,
  createMemo,
  on,
  type ParentProps,
  useContext,
} from 'solid-js';
import type { DriveLocation } from './core/types';
import { driveDestination } from './drive-route-navigation';
import {
  type DriveDetailTarget,
  detailRouteFromTarget,
  detailTargetFromRoute,
  listTrail,
  openedFromList,
  sameDocumentRoute,
} from './primitives/drive-detail-trail';
import {
  type DriveDocumentRoute,
  type DriveRouteParams,
  driveDocumentFromParams,
  driveDocumentRoute,
} from './primitives/drive-route';

type DriveDetailRootOptions = EntityDetailNavigationOptions & {
  location?: DriveLocation;
  /**
   * Opened from a sidebar shortcut (a favorite, the Databases section) rather
   * than a list: it opens at My Files and names no location.
   */
  shortcut?: boolean;
};

const MY_FILES: DriveLocation = { kind: 'tab', tab: 'owned' };

type DriveDetailNavigation = {
  activeCallId: Accessor<string | undefined>;
  entries: Accessor<readonly EntityDetailNavigationEntry[]>;
  active: Accessor<EntityDetailNavigationEntry | undefined>;
  /** Whether the breadcrumbs name a Drive list the open item is listed in. */
  showsLocation: Accessor<boolean>;
  navigate: (
    target: EntityDetailTarget,
    options?: EntityDetailNavigationOptions
  ) => boolean;
  openRoot: (
    target: EntityDetailTarget,
    options?: DriveDetailRootOptions
  ) => boolean;
  pop: () => void;
  popTo: (value: string) => void;
  clear: (options?: { replace?: boolean }) => void;
};

const Context = createContext<DriveDetailNavigation>();

function opensInline(
  inlineLayout: boolean,
  options?: EntityDetailNavigationOptions
) {
  if (!inlineLayout) return false;

  const event = options?.event;
  if (!event) return true;
  if (event.shiftKey) return false;
  if (event.metaKey) return false;
  if (event.ctrlKey) return false;
  if (event.altKey) return false;
  return true;
}

export function DriveDetailNavigationProvider(
  props: ParentProps<{ location: Accessor<DriveLocation> }>
) {
  const params = useParams<DriveRouteParams & { callId?: string }>();
  const navigate = useNavigate();
  const routeTrail = useRouteState(driveSplitRoute);
  const selectPreview = createPreviewSelectionGuard();
  const inlinePreviewLayout = useInlinePreviewLayout();
  const activeDocument = createMemo(() => driveDocumentFromParams(params));
  const activeCallId = () => params.callId;
  const activeTarget = createMemo(() =>
    detailTargetFromRoute(activeDocument())
  );

  createEffect(on(activeTarget, (target) => selectPreview(target)));

  const trail = (): DriveDetailTarget[] => {
    const restored = routeTrail();
    const endpoint = restored?.at(-1);
    const endpointMatches =
      endpoint !== undefined &&
      sameDocumentRoute(detailRouteFromTarget(endpoint), activeDocument());
    if (restored && endpointMatches) return restored;

    const target = activeTarget();
    if (!target) return [];
    return [target];
  };

  const entries = createMemo<EntityDetailNavigationEntry[]>(() =>
    trail().map((target, index) => ({
      value: `drive-detail:${index}:${detailRouteFromTarget(target).type}:${target.id}`,
      data: target,
    }))
  );
  const active = () => entries().at(-1);
  const showsLocation = () => {
    if (activeCallId()) return false;
    if (!activeDocument()) return true;
    const location = props.location();
    // Every document opened from outside Drive lands on My Files' route, so
    // only that route needs the trail to say it came from the list.
    if (location.kind === 'folder' || location.tab !== 'owned') return true;
    return openedFromList(trail());
  };

  const resolveTarget = (
    target: EntityDetailTarget,
    options?: EntityDetailNavigationOptions
  ):
    | { target: DriveDetailTarget; document: DriveDocumentRoute }
    | undefined => {
    if (!opensInline(inlinePreviewLayout(), options)) return;

    // An open from Drive is a click or Enter: a split already showing the
    // item comes forward with the keyboard.
    if (target.type === 'database' || target.type === 'form') {
      if (!selectPreview(target, undefined, { focus: true })) return;
      return {
        target: {
          type: target.type,
          id: target.id,
          fallbackName: target.fallbackName,
        },
        document: { id: target.id, type: target.type },
      };
    }
    if (target.type !== 'document') return;

    const blockType = entityDetailBlockType(target);
    if (!blockType) return;
    if (!selectPreview(target, undefined, { focus: true })) return;

    return {
      target,
      document: driveDocumentRoute({
        id: target.id,
        fileType: target.fileType ?? blockType,
        subType: target.subType?.type,
      }),
    };
  };

  const value: DriveDetailNavigation = {
    entries,
    activeCallId,
    active,
    showsLocation,

    navigate(target, options) {
      const resolved = resolveTarget(target, options);
      if (!resolved) return false;

      const currentTrail = trail();
      const endpoint = currentTrail.at(-1);
      const endpointMatches =
        endpoint !== undefined &&
        sameDocumentRoute(detailRouteFromTarget(endpoint), resolved.document);
      if (endpointMatches) return true;

      fireAndForget(
        navigate(driveDestination(props.location(), resolved.document), {
          state: [...currentTrail, resolved.target],
        }),
        'drive-view'
      );
      return true;
    },

    openRoot(target, options) {
      const resolved = resolveTarget(target, options);
      if (!resolved) return false;

      const location = options?.shortcut
        ? MY_FILES
        : (options?.location ?? props.location());
      fireAndForget(
        navigate(driveDestination(location, resolved.document), {
          state: options?.shortcut
            ? [resolved.target]
            : listTrail(resolved.target),
        }),
        'drive-view'
      );
      return true;
    },

    pop() {
      const currentEntries = entries();
      if (currentEntries.length > 1) {
        value.popTo(currentEntries.at(-2)!.value);
        return;
      }
      value.clear({ replace: true });
    },

    popTo(value) {
      const currentEntries = entries();
      const entryIndex = currentEntries.findIndex(
        (candidate) => candidate.value === value
      );
      if (entryIndex < 0) return;
      if (entryIndex === currentEntries.length - 1) return;

      const nextTrail = currentEntries
        .slice(0, entryIndex + 1)
        .map((candidate) => candidate.data)
        .filter(
          (candidate): candidate is DriveDetailTarget =>
            candidate.type === 'document' ||
            candidate.type === 'database' ||
            candidate.type === 'form'
        );
      const target = nextTrail.at(-1);
      if (!target) return;

      fireAndForget(
        navigate(
          driveDestination(props.location(), detailRouteFromTarget(target)),
          { state: nextTrail }
        ),
        'drive-view'
      );
    },

    clear(options) {
      // Location navigation already lands on a list route. Clearing again must
      // not climb out of the folder/tab the user just selected.
      if (!activeDocument() && !activeCallId()) return;
      selectPreview(undefined);
      fireAndForget(
        navigate(driveDestination(props.location()), {
          replace: options?.replace,
        }),
        'drive-view'
      );
    },
  };

  return <Context.Provider value={value}>{props.children}</Context.Provider>;
}

export function useOptionalDriveDetailNavigation():
  | DriveDetailNavigation
  | undefined {
  return useContext(Context);
}

export function useDriveDetailNavigation(): DriveDetailNavigation {
  const context = useContext(Context);
  if (!context) throw new Error('DriveDetailNavigationProvider is required');

  return context;
}
