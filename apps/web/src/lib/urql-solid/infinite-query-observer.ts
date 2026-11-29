import {
  type AnyVariables,
  type Client,
  type CombinedError,
  createRequest,
  type OperationContext,
  type OperationResult,
} from '@urql/core';
import { ResultAsync } from 'neverthrow';
import { match } from 'ts-pattern';
import type { UrqlObserver } from './observer';
import { QueryObserver } from './query-observer';
import {
  createReactiveSelection,
  type ReactiveSelection,
} from './reactive-selection';
import { lastSendOrder as latestSendOnPage, sendOrderOf } from './send-order';
import type {
  UrqlInfiniteData,
  UrqlInfiniteQueryOptions,
  UrqlInfiniteQueryRefetchOptions,
  UrqlInfiniteQueryResult,
  UrqlQueryOptions,
  UrqlQueryRefetchOptions,
} from './types';
import { getQueryStatus, ObserverResult, toCombinedError } from './utils';

/** What the pages on a list show of the sends after a moment (`readSince`). */
type ReadSince =
  | { kind: 'read' }
  | { kind: 'unread' }
  | { kind: 'waiting' }
  | { kind: 'failed'; error: CombinedError };

type InfiniteOptions<
  PageData,
  Variables extends AnyVariables,
  PageParam,
  SelectedData,
> = UrqlInfiniteQueryOptions<PageData, Variables, PageParam, SelectedData>;

type InfiniteResult<
  PageData,
  Variables extends AnyVariables,
  PageParam,
  SelectedData,
> = UrqlInfiniteQueryResult<PageData, Variables, PageParam, SelectedData>;

type Page<PageData, Variables extends AnyVariables, PageParam> = {
  pageIndex: number;
  pageParam: PageParam;
  variables: Variables;
  observer: QueryObserver<PageData, Variables>;
  unsubscribe: () => void;
};

type InfiniteQueryKey<PageParam> = {
  key: number;
  initialPageParam: PageParam;
  requestPolicy: unknown;
  context: Partial<OperationContext> | undefined;
};

type InfiniteQueryObserverState<SelectedData> = {
  previousData: SelectedData | undefined;
  enabled: boolean;
  fetchingNextPage: boolean;
  refetching: boolean;
  paginationError: CombinedError | undefined;
  /** A continuation page that failed to refetch; its stale rows stay mounted. */
  refetchError: CombinedError | undefined;
};

type NextPageParamResult<PageParam> = {
  pageParam: PageParam | null | undefined;
  error: CombinedError | null;
};

type SelectionCache<PageData, PageParam, SelectedData> = {
  pages: readonly PageData[];
  pageParams: readonly PageParam[];
  select: InfiniteOptions<
    PageData,
    AnyVariables,
    PageParam,
    SelectedData
  >['select'];
  previousData: SelectedData | undefined;
  selection: ReactiveSelection<SelectedData>;
};

/** Waits for a promise to settle, whatever its outcome. */
async function settled(promise: Promise<unknown>): Promise<void> {
  await ResultAsync.fromPromise(promise, () => undefined);
}

/** Runs `next` once `pending` settles; `pending`'s failure stays its own. */
async function afterSettled<T>(
  pending: Promise<unknown>,
  next: () => Promise<T>
): Promise<T> {
  await settled(pending);
  return next();
}

function sameReferences<T>(left: readonly T[], right: readonly T[]): boolean {
  return (
    left.length === right.length &&
    left.every((value, index) => Object.is(value, right[index]))
  );
}

function shallowEqualContext(
  left: Partial<OperationContext> | undefined,
  right: Partial<OperationContext> | undefined
): boolean {
  if (left === right) return true;
  if (!left || !right) return false;
  const leftKeys = Object.keys(left) as (keyof OperationContext)[];
  const rightKeys = Object.keys(right) as (keyof OperationContext)[];
  if (leftKeys.length !== rightKeys.length) return false;
  return leftKeys.every((key) => Object.is(left[key], right[key]));
}

function sameQuery<PageParam>(
  left: InfiniteQueryKey<PageParam> | undefined,
  right: InfiniteQueryKey<PageParam>
): boolean {
  return (
    left !== undefined &&
    left.key === right.key &&
    Object.is(left.initialPageParam, right.initialPageParam) &&
    left.requestPolicy === right.requestPolicy &&
    shallowEqualContext(left.context, right.context)
  );
}

/** Observer for a paginated set of live urql queries. */
export class InfiniteQueryObserver<
  PageData,
  Variables extends AnyVariables,
  PageParam,
  SelectedData = UrqlInfiniteData<PageData, PageParam>,
> implements
    UrqlObserver<
      InfiniteOptions<PageData, Variables, PageParam, SelectedData>,
      InfiniteResult<PageData, Variables, PageParam, SelectedData>
    >
{
  private client: Client;
  private options: InfiniteOptions<
    PageData,
    Variables,
    PageParam,
    SelectedData
  >;
  private queryKey: InfiniteQueryKey<PageParam> | undefined;
  private readonly pages: Page<PageData, Variables, PageParam>[] = [];
  private state: InfiniteQueryObserverState<SelectedData> = {
    previousData: undefined,
    enabled: true,
    fetchingNextPage: false,
    refetching: false,
    paginationError: undefined,
    refetchError: undefined,
  };
  private failedNextPage: Page<PageData, Variables, PageParam> | undefined;
  private currentResult!: InfiniteResult<
    PageData,
    Variables,
    PageParam,
    SelectedData
  >;
  private readonly result = new ObserverResult(() => this.getCurrentResult());
  // Keep selector scopes across status-only emissions. Live field dependencies
  // invalidate the selection even when its page references remain unchanged.
  private selectionCache:
    | SelectionCache<PageData, PageParam, SelectedData>
    | undefined;
  private emissionBatchDepth = 0;
  private pendingEmission = false;
  private actionController = new AbortController();
  private destroyed = false;
  private fetchNextPromise:
    | Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>>
    | undefined;
  private refetchPromise:
    | Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>>
    | undefined;
  /** Whether the refetch in `refetchPromise` throws its failures. */
  private refetchThrows = false;
  /** The latest send of any page, one since removed included. */
  private lastSendOrder = 0;
  /** The page's latest send when the latest refetch started. */
  private refetchFrom = 0;
  /** Each pending `readSince`, judged again on every emission. */
  private readonly readWaiters = new Set<() => void>();
  /** Pages fetched apart before they replace one; they send too. */
  private readonly detachedPages = new Set<
    Page<PageData, Variables, PageParam>
  >();

  constructor(
    client: Client,
    options: InfiniteOptions<PageData, Variables, PageParam, SelectedData>
  ) {
    this.client = client;
    this.options = options;
    this.currentResult = this.buildResult();
    this.applyOptions(options, client);
  }

  getCurrentResult(): InfiniteResult<
    PageData,
    Variables,
    PageParam,
    SelectedData
  > {
    return this.currentResult;
  }

  private buildResult(): InfiniteResult<
    PageData,
    Variables,
    PageParam,
    SelectedData
  > {
    const infiniteData = this.successfulPages();
    const selection = this.deriveSelectedData(infiniteData);
    const data = selection.data;
    let derivationError = selection.error;

    const pageResults = this.pages.map((page) =>
      page.observer.getCurrentResult()
    );
    this.noteLatestSend();
    const pageError = pageResults.find((page) => page.error)?.error ?? null;
    const fetching = pageResults.some((page) => page.fetching);
    const stale = pageResults.some((page) => page.stale);
    const pageIsFetching = pageResults.some((page) => page.isFetching);
    const fetched =
      pageResults.some((page) => page.isFetched) ||
      this.state.previousData !== undefined;
    let nextPageParam: PageParam | null | undefined;

    if (!derivationError) {
      const nextPage = this.resolveNextPageParam(infiniteData);
      nextPageParam = nextPage.pageParam;
      derivationError = nextPage.error;
    }

    const error =
      this.state.paginationError ??
      derivationError ??
      pageError ??
      this.state.refetchError ??
      null;
    const hasNextPage =
      !this.state.paginationError &&
      !derivationError &&
      nextPageParam !== null &&
      nextPageParam !== undefined;
    const isFetching =
      pageIsFetching || this.state.fetchingNextPage || this.state.refetching;
    const status = getQueryStatus(error, fetched);

    return {
      data,
      error,
      fetching,
      stale,
      status,
      fetchStatus: isFetching ? 'fetching' : 'idle',
      isPending: status === 'pending',
      isLoading: status === 'pending' && isFetching,
      isInitialLoading: status === 'pending' && isFetching,
      isFetching,
      isRefetching:
        this.state.refetching ||
        (fetched && !this.state.fetchingNextPage && pageIsFetching),
      isSuccess: status === 'success',
      isError: status === 'error',
      isEnabled: this.state.enabled,
      isFetched: fetched,
      hasNextPage,
      isFetchingNextPage: this.state.fetchingNextPage,
      isFetchNextPageError:
        this.state.paginationError !== undefined ||
        this.failedNextPage !== undefined,
      lastSendOrder: this.lastSendOrder,
      refetchFrom: this.refetchFrom,
      readSince: this.readSince,
      resetToInitialPage: this.resetToInitialPage,
      fetchNextPage: this.fetchNextPage,
      refetch: this.refetch,
    };
  }

  private deriveSelectedData(
    infiniteData: UrqlInfiniteData<PageData, PageParam>
  ): { data: SelectedData | undefined; error: CombinedError | null } {
    if (infiniteData.pages.length === 0) {
      this.selectionCache?.selection.dispose();
      this.selectionCache = undefined;
      return { data: this.state.previousData, error: null };
    }

    const select = this.options.select;
    const cached = this.selectionCache;
    if (
      cached !== undefined &&
      cached.select === select &&
      Object.is(cached.previousData, this.state.previousData) &&
      sameReferences(cached.pages, infiniteData.pages) &&
      sameReferences(cached.pageParams, infiniteData.pageParams)
    ) {
      const selected = cached.selection.current();
      return {
        ...selected,
        data:
          selected.error && selected.data === undefined
            ? this.state.previousData
            : selected.data,
      };
    }

    cached?.selection.dispose();
    const selection = createReactiveSelection(
      () => (select ? select(infiniteData) : (infiniteData as SelectedData)),
      () => {
        if (!this.destroyed) this.emit();
      }
    );

    this.selectionCache = {
      pages: infiniteData.pages,
      pageParams: infiniteData.pageParams,
      select,
      previousData: this.state.previousData,
      selection,
    };

    const selected = selection.current();
    return {
      ...selected,
      data:
        selected.error && selected.data === undefined
          ? this.state.previousData
          : selected.data,
    };
  }

  setReference(
    result: InfiniteResult<PageData, Variables, PageParam, SelectedData>
  ): void {
    this.result.setReference(result);
  }

  setOptions(
    options: InfiniteOptions<PageData, Variables, PageParam, SelectedData>,
    client: Client
  ): void {
    if (this.destroyed) return;
    this.applyOptions(options, client);
  }

  subscribe(
    listener: (
      result: InfiniteResult<PageData, Variables, PageParam, SelectedData>
    ) => void
  ): () => void {
    return this.result.subscribe(listener);
  }

  destroy(): void {
    if (this.destroyed) return;
    this.destroyed = true;
    this.selectionCache?.selection.dispose();
    this.cancelActions();
    this.destroyPages();
    this.result.clear();
    for (const judge of this.readWaiters) judge();
  }

  readonly resetToInitialPage = (): void => {
    if (this.destroyed) return;

    this.cancelActions();
    this.destroyPages(1);
    this.setState({ paginationError: undefined });
    this.emit();
  };

  readonly readSince = (
    order: number,
    signal?: AbortSignal
  ): Promise<'read' | 'unread'> =>
    new Promise((resolve, reject) => {
      const judge = () => {
        const now =
          signal?.aborted || this.destroyed
            ? ({ kind: 'unread' } as const)
            : this.readSinceNow(order);
        if (now.kind === 'waiting') return;
        this.readWaiters.delete(judge);
        signal?.removeEventListener('abort', judge);
        match(now)
          .with({ kind: 'read' }, { kind: 'unread' }, ({ kind }) =>
            resolve(kind)
          )
          .with({ kind: 'failed' }, ({ error }) => reject(error))
          .exhaustive();
      };
      this.readWaiters.add(judge);
      signal?.addEventListener('abort', judge, { once: true });
      judge();
    });

  /** What the pages show now of the sends after `order` (see `readSince`). */
  private readSinceNow(order: number): ReadSince {
    // A refetch or Load More still running may replace or add a page.
    if (this.state.refetching || this.state.fetchingNextPage) {
      return { kind: 'waiting' };
    }
    let now: ReadSince = { kind: 'read' };
    for (const page of this.pages) {
      const result = page.observer.getCurrentResult();
      if (result.fetching || result.stale || result.hasNext) {
        // The answer to a send from before `order` can predate it.
        if ((page.observer.lastSendOrder() ?? 0) <= order) {
          return { kind: 'unread' };
        }
        now = { kind: 'waiting' };
        continue;
      }
      const shown = page.observer.shownAnswer();
      if (shown && shown.order > order) {
        if (shown.error) return { kind: 'failed', error: shown.error };
        continue;
      }
      // The rows came from the cache, or answer an earlier send (a cancelled
      // send leaves its answer). A later reply that failed over them failed
      // the read; any other reply has yet to read the list.
      const answered = result.operation && sendOrderOf(result.operation);
      if (result.error && answered !== undefined && answered > order) {
        return { kind: 'failed', error: result.error };
      }
      return { kind: 'unread' };
    }
    return now;
  }

  readonly fetchNextPage = (
    refetchOptions: UrqlQueryRefetchOptions = {}
  ): Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>> => {
    if (this.fetchNextPromise) return this.fetchNextPromise;

    const signal = this.actionController.signal;
    const pendingRefetch = this.refetchPromise;
    // A failed refetch belongs to whoever started it; this page still loads.
    const action = pendingRefetch
      ? afterSettled(pendingRefetch, () =>
          this.runFetchNextPage(refetchOptions, signal)
        )
      : this.runFetchNextPage(refetchOptions, signal);
    const trackedAction = action.finally(() => {
      if (this.fetchNextPromise === trackedAction) {
        this.fetchNextPromise = undefined;
      }
    });

    this.fetchNextPromise = trackedAction;

    return trackedAction;
  };

  readonly refetch = ({
    fresh = false,
    signal: caller,
    ...refetchOptions
  }: UrqlInfiniteQueryRefetchOptions = {}): Promise<
    InfiniteResult<PageData, Variables, PageParam, SelectedData>
  > => {
    if (caller?.aborted) return Promise.resolve(this.actionResult());
    const pending = this.refetchPromise;
    // A caller that needs failures thrown never joins a refetch that keeps them.
    const stricter =
      refetchOptions.throwOnError === true && !this.refetchThrows;
    if (pending && (fresh || stricter))
      return this.refetchAfter(pending, refetchOptions, caller);
    // One that keeps failures never inherits a strict refetch's rejection.
    if (pending)
      return this.refetchThrows && refetchOptions.throwOnError !== true
        ? afterSettled(pending, async () => this.actionResult())
        : pending;

    const pendingFetchNext = this.fetchNextPromise;
    // A refetch other callers join must start whatever this caller stops
    // waiting for, so one that can stop waits for Load More on its own.
    if (pendingFetchNext && caller) {
      return this.refetchAfter(pendingFetchNext, refetchOptions, caller);
    }
    const signal = this.actionController.signal;
    const action = pendingFetchNext
      ? afterSettled(pendingFetchNext, () =>
          this.runRefetch(refetchOptions, signal)
        )
      : this.runRefetch(refetchOptions, signal);
    const trackedAction = action.finally(() => {
      if (this.refetchPromise === trackedAction) {
        this.refetchPromise = undefined;
      }
    });

    this.refetchPromise = trackedAction;
    this.refetchThrows = refetchOptions.throwOnError === true;

    return trackedAction;
  };

  /** Keeps the latest send of the pages there are now, detached ones too. */
  private noteLatestSend(): void {
    for (const page of this.pages) this.noteSendOf(page);
    for (const page of this.detachedPages) this.noteSendOf(page);
  }

  private noteSendOf(page: Page<PageData, Variables, PageParam>): void {
    this.lastSendOrder = Math.max(
      this.lastSendOrder,
      page.observer.lastSendOrder() ?? 0
    );
  }

  /**
   * A refetch that starts after `pending` (a refetch, which may have read too
   * early, or a Load More). Whatever cancels `pending` while it waits (a
   * stop, a pagination reset) cancels it too: it then sends nothing, leaving
   * the floor to the read a reader that resumes at once sends. So does
   * `caller` aborting.
   */
  private async refetchAfter(
    pending: Promise<unknown>,
    refetchOptions: UrqlQueryRefetchOptions,
    caller: AbortSignal | undefined
  ): Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>> {
    const signal = this.actionController.signal;
    // Its outcome belongs to whoever started it.
    await settled(pending);
    if (signal.aborted) return this.actionResult();
    // One started after `pending` settled is late enough to join.
    return this.refetch({ ...refetchOptions, signal: caller });
  }

  private applyOptions(
    options: InfiniteOptions<PageData, Variables, PageParam, SelectedData>,
    client: Client
  ): void {
    this.batchEmissions(() => {
      const wasEnabled = this.state.enabled;
      const previousResult = this.getCurrentResult();
      this.options = options;
      this.client = client;

      if (options.enabled === false || options.variables === undefined) {
        this.cancelActions();
        this.setState({ enabled: false });

        for (const page of this.pages) {
          page.observer.setOptions(this.pageOptions(page, false), client);
        }
        this.emit();
        return;
      }

      const initialVariables = options.variables(options.initialPageParam, 0);
      const request = createRequest<PageData, Variables>(
        options.query,
        initialVariables
      );
      const queryKey: InfiniteQueryKey<PageParam> = {
        key: request.key,
        initialPageParam: options.initialPageParam,
        requestPolicy: options.requestPolicy,
        context: options.context,
      };
      const queryChanged = !sameQuery(this.queryKey, queryKey);

      if (queryChanged) {
        this.cancelActions();
        this.setState({
          previousData:
            options.keepPreviousData !== false
              ? previousResult.data
              : undefined,
          paginationError: undefined,
        });
        this.queryKey = queryKey;
        this.destroyPages();
      }

      this.setState({ enabled: true });
      if (this.pages.length === 0) {
        this.appendPage(options.initialPageParam, 0, initialVariables);
      } else if (!wasEnabled) {
        for (const page of this.pages) {
          page.observer.setOptions(this.pageOptions(page, true), client);
        }
      }
      this.emit();
    });
  }

  private pageOptions(
    page: Pick<
      Page<PageData, Variables, PageParam>,
      'pageIndex' | 'pageParam' | 'variables'
    >,
    enabled: boolean
  ): UrqlQueryOptions<PageData, Variables> {
    return {
      query: this.options.query,
      variables: page.variables,
      client: this.client,
      enabled,
      requestPolicy: this.options.requestPolicy,
      context: this.options.context,
      keepPreviousData: true,
      onResult: (result: OperationResult<PageData, Variables>) =>
        this.options.onResult?.(result, {
          pageIndex: page.pageIndex,
          pageParam: page.pageParam,
        }),
    };
  }

  /**
   * Pages are created only while enabled, and an enabled query always has
   * variables; a disabled one has none to build.
   */
  private pageVariables(pageParam: PageParam, pageIndex: number): Variables {
    const { variables } = this.options;
    if (!variables) {
      throw new Error('infinite query built a page while it had no variables');
    }
    return variables(pageParam, pageIndex);
  }

  private createPage(
    pageParam: PageParam,
    pageIndex: number,
    variables = this.pageVariables(pageParam, pageIndex),
    executeImmediately = true
  ): Page<PageData, Variables, PageParam> {
    const descriptor = { pageIndex, pageParam, variables };
    const observer = new QueryObserver<PageData, Variables>(
      this.client,
      this.pageOptions(descriptor, this.state.enabled),
      executeImmediately
    );
    const page: Page<PageData, Variables, PageParam> = {
      ...descriptor,
      observer,
      unsubscribe: () => undefined,
    };
    page.unsubscribe = observer.subscribe(() => this.handlePageUpdate(page));

    return page;
  }

  private appendPage(
    pageParam: PageParam,
    pageIndex: number,
    variables = this.pageVariables(pageParam, pageIndex),
    executeImmediately = true
  ): Page<PageData, Variables, PageParam> {
    const page = this.createPage(
      pageParam,
      pageIndex,
      variables,
      executeImmediately
    );

    this.pages.push(page);
    this.emit();

    return page;
  }

  private destroyPage(page: Page<PageData, Variables, PageParam>): void {
    // A page discarded before the next result keeps its send counted.
    this.noteSendOf(page);
    this.detachedPages.delete(page);
    page.unsubscribe();
    page.observer.destroy();
  }

  private handlePageUpdate(page: Page<PageData, Variables, PageParam>): void {
    const result = page.observer.getCurrentResult();

    if (
      this.failedNextPage === page &&
      result.isFetched &&
      !result.isFetching &&
      !result.error
    ) {
      this.failedNextPage = undefined;
    }

    this.emit();
  }

  private cancelActions(): void {
    this.actionController.abort();
    this.actionController = new AbortController();
    this.fetchNextPromise = undefined;
    this.refetchPromise = undefined;
    this.failedNextPage = undefined;
    this.setState({
      fetchingNextPage: false,
      refetching: false,
      refetchError: undefined,
    });
  }

  private destroyPages(fromIndex = 0): void {
    for (const page of this.pages.splice(fromIndex)) this.destroyPage(page);
  }

  private successfulPages(
    pages = this.pages
  ): UrqlInfiniteData<PageData, PageParam> {
    const data: PageData[] = [];
    const pageParams: PageParam[] = [];
    for (const page of pages) {
      const result = page.observer.getCurrentResult();
      if (result.data !== undefined) {
        data.push(result.data);
        pageParams.push(page.pageParam);
      }
    }
    return { pages: data, pageParams };
  }

  private resolveNextPageParam(
    data = this.successfulPages()
  ): NextPageParamResult<PageParam> {
    const lastPage = data.pages.at(-1);
    if (lastPage === undefined || data.pageParams.length === 0) {
      return { pageParam: undefined, error: null };
    }

    const lastPageParam = data.pageParams[
      data.pageParams.length - 1
    ] as PageParam;

    try {
      return {
        pageParam: this.options.getNextPageParam(
          lastPage,
          data.pages,
          lastPageParam,
          data.pageParams
        ),
        error: null,
      };
    } catch (cause) {
      return { pageParam: undefined, error: toCombinedError(cause) };
    }
  }

  private async runFetchNextPage(
    refetchOptions: UrqlQueryRefetchOptions,
    signal: AbortSignal
  ): Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>> {
    if (signal.aborted || this.destroyed || !this.state.enabled) {
      return this.actionResult();
    }

    const nextPage = this.resolveNextPageParam();

    if (nextPage.error) {
      this.setState({ paginationError: nextPage.error });
      this.emit();

      if (refetchOptions.throwOnError) throw nextPage.error;

      return this.actionResult();
    }

    const pageParam = nextPage.pageParam;
    if (pageParam === null || pageParam === undefined) {
      return this.actionResult();
    }

    const existing = this.pages.find(
      (page) =>
        Object.is(page.pageParam, pageParam) &&
        page.observer.getCurrentResult().data === undefined
    );
    const duplicate = this.pages.some(
      (page) => Object.is(page.pageParam, pageParam) && page !== existing
    );

    if (duplicate) {
      const error = toCombinedError(
        new Error('infinite query returned a repeated page parameter')
      );

      this.setState({ paginationError: error });
      this.emit();

      if (refetchOptions.throwOnError) throw error;

      return this.actionResult();
    }

    this.failedNextPage = undefined;
    this.setState({ fetchingNextPage: true });
    this.emit();

    // Building the page runs the caller's variables, which can throw; the
    // finally below must still end fetchingNextPage.
    let page = existing;
    try {
      page ??= this.appendPage(pageParam, this.pages.length, undefined, false);
      await page.observer.refetch(refetchOptions);

      if (signal.aborted) return this.actionResult();

      const error = page.observer.getCurrentResult().error;

      this.failedNextPage = error ? page : undefined;
      this.emit();

      return this.actionResult();
    } catch (cause) {
      if (signal.aborted) return this.actionResult();

      this.failedNextPage = page;
      this.emit();

      throw cause;
    } finally {
      if (!signal.aborted) {
        this.setState({ fetchingNextPage: false });
        this.emit();
      }
    }
  }

  private async runRefetch(
    refetchOptions: UrqlQueryRefetchOptions,
    signal: AbortSignal
  ): Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>> {
    // A run cancelled before it starts sends nothing: it leaves the floor
    // to the refetch that did start, perhaps one already out after it.
    if (signal.aborted || this.destroyed || !this.state.enabled) {
      return this.actionResult();
    }
    const targetPageCount = Math.max(1, this.pages.length);

    this.failedNextPage = undefined;
    this.setState({
      refetching: true,
      paginationError: undefined,
      refetchError: undefined,
    });
    this.emit();

    try {
      // A consumer can dispose or disable the query as it hears the
      // refetch start: it then sends nothing.
      if (signal.aborted || this.destroyed || !this.state.enabled) {
        return this.actionResult();
      }
      // Every send of this run, the pages it reads again and their
      // replacements, comes after this one.
      this.refetchFrom = latestSendOnPage();
      if (this.pages.length === 0) {
        const firstPage = this.appendPage(
          this.options.initialPageParam,
          0,
          undefined,
          false
        );

        await firstPage.observer.refetch(refetchOptions);
      } else {
        await this.pages[0]?.observer.refetch(refetchOptions);
      }

      if (signal.aborted) return this.actionResult();

      for (let pageIndex = 1; pageIndex < targetPageCount; pageIndex += 1) {
        if (signal.aborted || this.destroyed || !this.state.enabled) break;

        const previousData = this.successfulPages(
          this.pages.slice(0, pageIndex)
        );

        if (previousData.pages.length !== pageIndex) {
          this.destroyPages(pageIndex);
          break;
        }

        const nextPage = this.resolveNextPageParam(previousData);

        if (nextPage.error) {
          this.setState({ paginationError: nextPage.error });
          this.emit();
          if (refetchOptions.throwOnError) throw nextPage.error;
          break;
        }

        const expectedPageParam = nextPage.pageParam;
        if (expectedPageParam === null || expectedPageParam === undefined) {
          this.destroyPages(pageIndex);
          break;
        }

        const page = this.pages[pageIndex];

        if (page && Object.is(page.pageParam, expectedPageParam)) {
          await page.observer.refetch(refetchOptions);
        } else if (
          !(await this.replacePage(
            pageIndex,
            expectedPageParam,
            refetchOptions,
            signal
          ))
        ) {
          break;
        }
      }

      return this.actionResult();
    } catch (cause) {
      if (signal.aborted) return this.actionResult();
      throw cause;
    } finally {
      if (!signal.aborted) {
        this.setState({ refetching: false });
        this.emit();
      }
    }
  }

  /**
   * Fetches the page behind a changed cursor before swapping it in. The stale
   * page it replaces stays mounted until its rows have arrived, so the list
   * keeps its height and the viewport its scroll position. A failed fetch
   * keeps the stale page and reports the error; the chain stops there.
   */
  private async replacePage(
    pageIndex: number,
    pageParam: PageParam,
    refetchOptions: UrqlQueryRefetchOptions,
    signal: AbortSignal
  ): Promise<boolean> {
    const replacement = this.createPage(pageParam, pageIndex, undefined, false);
    this.detachedPages.add(replacement);
    // A cancelled action releases the detached page at once, not when its
    // network result eventually lands.
    const abort = () => this.destroyPage(replacement);
    signal.addEventListener('abort', abort, { once: true });
    let replaced = false;
    try {
      try {
        await replacement.observer.refetch(refetchOptions);
      } catch (cause) {
        // A strict refetch throws before the result below is read; the
        // detached page is destroyed, so the list keeps its error here.
        if (!signal.aborted && !this.destroyed)
          this.setState({ refetchError: toCombinedError(cause) });
        throw cause;
      }
      if (signal.aborted || this.destroyed) return false;
      const result = replacement.observer.getCurrentResult();
      if (result.data === undefined) {
        this.setState({ refetchError: result.error ?? undefined });
        return false;
      }
      const stale = this.pages[pageIndex];
      this.detachedPages.delete(replacement);
      this.pages.splice(pageIndex, 1, replacement);
      if (stale) this.destroyPage(stale);
      replaced = true;
      this.emit();
      return true;
    } finally {
      signal.removeEventListener('abort', abort);
      if (!replaced) this.destroyPage(replacement);
    }
  }

  private setState(
    nextState: Partial<InfiniteQueryObserverState<SelectedData>>
  ): void {
    this.state = { ...this.state, ...nextState };
  }

  private actionResult(): InfiniteResult<
    PageData,
    Variables,
    PageParam,
    SelectedData
  > {
    return this.result.getActionResult();
  }

  private batchEmissions(update: () => void): void {
    this.emissionBatchDepth += 1;
    try {
      update();
    } finally {
      this.emissionBatchDepth -= 1;
      if (this.emissionBatchDepth === 0 && this.pendingEmission) {
        this.pendingEmission = false;
        this.emitNow();
      }
    }
  }

  private emit(): void {
    if (this.emissionBatchDepth > 0) {
      this.pendingEmission = true;
      return;
    }
    this.emitNow();
  }

  private emitNow(): void {
    this.currentResult = this.buildResult();
    this.result.notify();
    for (const judge of this.readWaiters) judge();
  }
}

/** Creates an observer for {@link createUrqlInfiniteQuery}. */
export function createInfiniteQueryObserver<
  PageData,
  Variables extends AnyVariables,
  PageParam,
  SelectedData = UrqlInfiniteData<PageData, PageParam>,
>(
  client: Client,
  options: InfiniteOptions<PageData, Variables, PageParam, SelectedData>
): InfiniteQueryObserver<PageData, Variables, PageParam, SelectedData> {
  return new InfiniteQueryObserver(client, options);
}
