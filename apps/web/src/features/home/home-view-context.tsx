import { channelsSearch } from '@app/features/channels-view/channels-route';
import { driveSearch } from '@app/features/drive-view/primitives/drive-search';
import type { FacetSelection } from '@app/features/soup/filters/facets/types';
import { makePersistedState } from '@app/lib/persistence';
import {
  createSearchParams,
  type SerializedSearchParams,
  useNavigate,
  useParams,
} from '@app/lib/split-router';
import {
  homeChannelRoute,
  homeDocumentRoute,
  homePreviewRoute,
  homeSplitRoute,
} from '@app/routes/routes';
import {
  createPreviewSelectionGuard,
  type PreviewYieldOptions,
} from '@components/app/createPreviewSelectionGuard';
import {
  type PreviewBlockTarget,
  type PreviewSelection,
  previewBlockTarget,
} from '@components/app/previewTarget';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { createAssertedContextProvider } from '@core/context/createContext';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import type { ContextProviderProps } from '@solid-primitives/context';
import deepEqual from 'fast-deep-equal';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import {
  createStore,
  produce,
  reconcile,
  type SetStoreFunction,
  type Store,
} from 'solid-js/store';
import { useHomeCalendarPreview } from './home-calendar-preview';
import {
  type HomePreviewNavigation,
  homeDetailSearch,
  homePreviewTargetNavigation,
} from './home-preview-navigation';
import { homeDetailParamsFromRoute, homePreviewTarget } from './home-route';
import { homeProjectSearch, isHomeDocumentType } from './home-route-schema';
import { homeTabSearch, homeTabSearchCodec } from './home-tab-search';
import { createHomeViewPersistence, normalizeHomeFacets } from './persistence';
import type {
  HomeGroupBy,
  HomeTab,
  HomeViewState,
  HomeViewStateOptions,
} from './types';

type HomeViewProviderProps = ContextProviderProps & {
  initialState?: HomeViewStateOptions;
};

export type HomeComposerFocusRequest = { channelId: string; id: number };

export type HomePreviewOptions = {
  /** A click or Enter: a split already showing the item takes the keyboard. */
  activate?: boolean;
  /** Enter: a conversation's composer takes focus. */
  focusComposer?: boolean;
};

export type HomeViewContext = {
  state: Store<HomeViewState>;
  setState: SetStoreFunction<HomeViewState>;
  /** The block the route currently opens inline, if any. */
  previewTarget: Accessor<PreviewBlockTarget | undefined>;
  /** Re-aim a target when the selected row is opened again at the same URL. */
  previewNavigationRequest: Accessor<number>;
  /** Whether the route opens the Calendar view inline. */
  calendarOpen: Accessor<boolean>;
  /** The event Home's calendar shows, while it shows one. */
  calendarEventId: Accessor<string | undefined>;
  /** Bumped when the open calendar event is requested again, to re-aim in place. */
  calendarRefocus: Accessor<number>;
  openPreview: (
    entity: PreviewSelection,
    options?: HomePreviewOptions
  ) => boolean;
  /**
   * Set when Enter previews a conversation: its composer takes focus, also
   * when it was already open. Any other preview clears it.
   */
  composerFocusRequest: Accessor<HomeComposerFocusRequest | undefined>;
  /** Keyboard focus back to the list, on its focused row; false without one. */
  focusList: () => boolean;
  /** The list supplies `focusList` for as long as it is mounted. */
  registerListFocus: (focus: () => boolean) => void;
  closePreview: () => void;
  /**
   * Bumped when New chat should focus the idle composer, including when that
   * pane is already showing so a no-op navigation cannot remount it.
   */
  newChatFocusRequest: Accessor<number>;
  /** Return to the start pane and ask the idle composer to take focus. */
  startNewChat: () => void;
  /** Open a session the composer just started; the list highlights its row once listed. */
  openStartedSession: (id: string) => void;
  /** The started session whose row the list has yet to highlight. */
  startedSessionToHighlight: Accessor<string | undefined>;
  clearStartedSessionToHighlight: () => void;
  setTab: (tab: HomeTab) => void;
  setFacets: (facets: FacetSelection) => void;
};

function defaultGroupBy(): HomeGroupBy {
  return 'date';
}

export const [HomeViewProvider, useHomeView] = createAssertedContextProvider<
  HomeViewContext,
  HomeViewProviderProps
>('HomeView', (props) => {
  const panel = useSplitPanelOrThrow();
  const userId = useUserId();
  const navigate = useNavigate();
  const routeParams =
    useParams<Parameters<typeof homeDetailParamsFromRoute>[0]>();
  const [channelSearch] = createSearchParams(channelsSearch);
  const [documentSearch] = createSearchParams(driveSearch);
  const [projectSearch] = createSearchParams(homeProjectSearch);
  const [tabSearch] = createSearchParams(homeTabSearch);
  const selectPreview = createPreviewSelectionGuard();
  const initial = props.initialState ?? {};
  const initialTab = initial.tab ?? 'signal';
  const [persistedState, setState] = makePersistedState(
    createStore<HomeViewState>({
      tab: initialTab,
      search: initial.search ?? '',
      groupBy: initial.groupBy ?? defaultGroupBy(),
      facets: normalizeHomeFacets(initial.facets),
    }),
    createHomeViewPersistence({
      handle: panel.handle,
      userId,
      restoreEntryState: props.initialState === undefined,
      restorePreferences: initial.facets === undefined,
    })
  );

  const state = persistedState;

  createEffect(
    on(
      () => tabSearch.tab,
      (tab) => {
        if (state.tab === tab) return;
        setState(
          produce((draft) => {
            draft.tab = tab;
            draft.groupBy = defaultGroupBy();
          })
        );
      }
    )
  );

  const previewTarget = createMemo<PreviewBlockTarget | undefined>(() => {
    const params = homeDetailParamsFromRoute(routeParams);
    if (!params) return;
    return homePreviewTarget(params, {
      channel: channelSearch,
      document: documentSearch,
      project: projectSearch,
    });
  });
  const withTab = (
    search: Record<string, SerializedSearchParams | undefined>
  ) => ({
    ...search,
    [homeTabSearch.namespace]: homeTabSearchCodec.serialize({
      tab: state.tab,
    }),
  });
  const { calendarOpen, calendarEventId, calendarRefocus, openCalendarEvent } =
    useHomeCalendarPreview(withTab);
  const navigateDetail = (
    { params, search }: HomePreviewNavigation,
    replace = false
  ) => {
    const { blockType, previewId } = params;
    const target =
      blockType === 'channel'
        ? { route: homeChannelRoute, params: { channelId: previewId } }
        : isHomeDocumentType(blockType)
          ? {
              route: homeDocumentRoute,
              params: { documentType: blockType, documentId: previewId },
            }
          : { route: homePreviewRoute, params };
    fireAndForget(
      navigate(target, { replace, search: withTab(search) }),
      'home-view'
    );
  };
  const navigateTarget = (target: PreviewBlockTarget, replace = false) =>
    navigateDetail(homePreviewTargetNavigation(target), replace);
  const [startedSessionToHighlight, setStartedSessionToHighlight] =
    createSignal<string>();
  const closePreview = () => {
    setStartedSessionToHighlight(undefined);
    fireAndForget(
      navigate(
        { route: homeSplitRoute, params: {} },
        { search: withTab(homeDetailSearch()) }
      ),
      'home-view'
    );
  };
  const [newChatFocusRequest, setNewChatFocusRequest] = createSignal(0);
  const startNewChat = () => {
    setNewChatFocusRequest((id) => id + 1);
    closePreview();
  };
  const [previewNavigationRequest, setPreviewNavigationRequest] =
    createSignal(0);
  const [composerFocusRequest, setComposerFocusRequest] =
    createSignal<HomeComposerFocusRequest>();
  let lastComposerFocusRequestId = 0;
  const openPreview = (
    entity: PreviewSelection,
    options?: HomePreviewOptions
  ) => {
    setStartedSessionToHighlight(undefined);
    if (entity.type === 'calendar_event') {
      setComposerFocusRequest(undefined);
      return openCalendarEvent(entity, options);
    }
    const target = previewBlockTarget(entity);
    const focusComposer =
      options?.focusComposer === true && target.blockType === 'channel';
    setComposerFocusRequest(
      focusComposer
        ? { channelId: target.blockId, id: ++lastComposerFocusRequestId }
        : undefined
    );
    // A click or Enter hands the split already showing the item the keyboard.
    // Anything else follows the keyboard (a cursor move, or moving on from a
    // done), so the list keeps its keys.
    const followsKeyboard = options?.activate !== true;
    return openPreviewTarget(
      target,
      followsKeyboard ? { keepActive: true } : { focus: true },
      followsKeyboard
    );
  };
  const [listFocus, setListFocus] = createSignal<() => boolean>();
  const registerListFocus = (focus: () => boolean) => {
    setListFocus(() => focus);
    onCleanup(() =>
      setListFocus((current) => (current === focus ? undefined : current))
    );
  };
  const openPreviewTarget = (
    target: PreviewBlockTarget,
    yieldOptions: PreviewYieldOptions,
    followsKeyboard: boolean
  ) => {
    if (!selectPreview.canSelect(target, undefined, yieldOptions)) return false;
    const current = previewTarget();
    if (
      current &&
      deepEqual(
        homePreviewTargetNavigation(current),
        homePreviewTargetNavigation(target)
      )
    ) {
      // Following the keyboard onto the item already shown (Home on the first
      // row) changes nothing. Asking again locates it afresh, as a click
      // does, and the preview then sends a focus move inside it to the page:
      // n in a thread whose Reply had focus dropped the keyboard.
      if (followsKeyboard) return true;
      setPreviewNavigationRequest((count) => count + 1);
      return true;
    }
    navigateTarget(target);
    return true;
  };

  createEffect(
    on(previewTarget, (target, previous) => {
      // Back and Forward leave focus in the list, as a keyboard move does.
      if (selectPreview(target, undefined, { keepActive: true })) return;
      if (previous) navigateTarget(previous, true);
      else
        fireAndForget(
          navigate(
            { route: homeSplitRoute, params: {} },
            { replace: true, search: withTab(homeDetailSearch()) }
          ),
          'home-view'
        );
    })
  );

  const setTab = (tab: HomeTab) => {
    if (state.tab === tab) return;
    setState(
      produce((draft) => {
        draft.tab = tab;
        draft.groupBy = defaultGroupBy();
      })
    );
    closePreview();
  };

  const setFacets = (facets: FacetSelection) => {
    setState('facets', reconcile(normalizeHomeFacets(facets)));
  };

  return {
    state,
    setState,
    previewTarget,
    previewNavigationRequest,
    calendarOpen,
    calendarEventId,
    calendarRefocus,
    openPreview,
    composerFocusRequest,
    focusList: () => listFocus()?.() ?? false,
    registerListFocus,
    closePreview,
    newChatFocusRequest,
    startNewChat,
    openStartedSession: (id: string) => {
      openPreview({ type: 'agent_session', id });
      setStartedSessionToHighlight(id);
    },
    startedSessionToHighlight,
    clearStartedSessionToHighlight: () =>
      setStartedSessionToHighlight(undefined),
    setTab,
    setFacets,
  };
});
