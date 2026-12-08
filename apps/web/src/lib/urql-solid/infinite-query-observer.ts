import { anyAbortSignal, untilAborted } from '@core/util/abort-signal';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  type AnyVariables,
  type Client,
  type CombinedError,
  createRequest,
  getOperationName,
  type OperationContext,
  type OperationResult,
} from '@urql/core';
import { ResultAsync } from 'neverthrow';
import { InfinitePageReads, type PageChain } from './infinite-page-reads';
import { InfiniteSelection } from './infinite-selection';
import type { UrqlObserver } from './observer';
import { QueryObserver } from './query-observer';
import { lastSendOrder as latestSendOnPage } from './send-order';
import {
  firstRequestIn,
  TRACE_PARENT_CONTEXT_KEY,
} from './trace-parent-exchange';
import type {
  UrqlInfiniteData,
  UrqlInfiniteQueryFetchNextPageOptions,
  UrqlInfiniteQueryOptions,
  UrqlInfiniteQueryPageError,
  UrqlInfiniteQueryRefetchOptions,
  UrqlInfiniteQueryResult,
  UrqlQueryOptions,
  UrqlQueryRefetchOptions,
  UrqlQueryResult,
} from './types';
import { getQueryStatus, ObserverResult, toCombinedError } from './utils';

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

type PageErrorOrigin = 'background' | 'explicit';

const EMPTY_PAGE_ERRORS: readonly UrqlInfiniteQueryPageError[] = [];

type Page<PageData, Variables extends AnyVariables, PageParam> = {
  pageIndex: number;
  pageParam: PageParam;
  variables: Variables;
  observer: QueryObserver<PageData, Variables>;
  unsubscribe: () => void;
  /** Origin of this continuation page's current error, when loaded via fetchNextPage. */
  errorOrigin?: PageErrorOrigin;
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
  paginationErrorOrigin?: PageErrorOrigin;
  /** A continuation page that failed to refetch; its stale rows stay mounted. */
  refetchError: CombinedError | undefined;
  /** Continuation pages are being read again from the cursors that follow. */
  repairing: boolean;
  /** A repair read that failed; its stale page stays mounted. */
  repairError: CombinedError | undefined;
};

type NextPageParamResult<PageParam> = {
  pageParam: PageParam | null | undefined;
  error: CombinedError | null;
};

type ContinuationCheck<PageParam> =
  | { kind: 'holds' }
  | { kind: 'unknown' }
  | {
      kind: 'broken';
      pageIndex: number;
      pageParam: PageParam | null | undefined;
    };

/** What a replacement page must show before it takes the stale page's place. */
type ReplacementCheck = {
  /** A response that carries an error too keeps the stale page. */
  complete?: boolean;
  /** The replacement is still the page the chain wants there. */
  current?: () => boolean;
};

/**
 * How a repair pass ended: the chain checked, a page behind it moved, a read
 * failed, or it was stopped.
 */
type RepairPassEnd = 'done' | 'moved' | 'failed' | 'stopped';

type RefetchScope = NonNullable<UrqlInfiniteQueryRefetchOptions['scope']>;

/** What one repair pass did, for its span. */
type RepairCounts = { read: number; dropped: number };

/**
 * A pass that a moving page cut short waits before the next one, longer each
 * time it keeps moving, so the reads that move it get their turn.
 */
const REPAIR_PAUSE_MIN_MS = 250;
const REPAIR_PAUSE_MAX_MS = 8_000;

type ReplaceOutcome =
  | { kind: 'replaced' }
  | { kind: 'failed'; error: CombinedError | undefined }
  | { kind: 'outdated' }
  | { kind: 'cancelled' };

/** Waits for a promise to settle, whatever its outcome. */
async function settled(promise: Promise<unknown>): Promise<void> {
  await ResultAsync.fromPromise(promise, () => undefined);
}

/** Waits for `pending` to settle, or for any of `signals` to abort first. */
async function settledUnlessAborted(
  pending: Promise<unknown>,
  signals: readonly (AbortSignal | undefined)[]
): Promise<void> {
  const done = new AbortController();
  const live = signals.filter((signal) => signal !== undefined);
  try {
    await settled(
      untilAborted(settled(pending), anyAbortSignal([...live, done.signal]))
    );
  } finally {
    // Releases the listeners on signals that outlive the wait.
    done.abort();
  }
}

/** Runs `next` once `pending` settles; `pending`'s failure stays its own. */
async function afterSettled<T>(
  pending: Promise<unknown>,
  next: () => Promise<T>
): Promise<T> {
  await settled(pending);
  return next();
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
    repairing: false,
    repairError: undefined,
  };
  private failedNextPage: Page<PageData, Variables, PageParam> | undefined;
  private currentResult!: InfiniteResult<
    PageData,
    Variables,
    PageParam,
    SelectedData
  >;
  private readonly result = new ObserverResult(() => this.getCurrentResult());
  private readonly selection = new InfiniteSelection<
    PageData,
    PageParam,
    SelectedData
  >(
    {
      select: () => this.options.select,
      previousData: () => this.state.previousData,
    },
    () => {
      if (!this.destroyed) this.emit();
    }
  );
  private emissionBatchDepth = 0;
  private pendingEmission = false;
  private actionController = new AbortController();
  private destroyed = false;
  private fetchNextPromise:
    | Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>>
    | undefined;
  private fetchNextOrigin: PageErrorOrigin = 'explicit';
  private fetchNextTarget: Page<PageData, Variables, PageParam> | undefined;
  private fetchNextSettled = false;
  private refetchPromise:
    | Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>>
    | undefined;
  private repairController = new AbortController();
  private repairPromise: Promise<void> | undefined;
  private repairPause: ReturnType<typeof setTimeout> | undefined;
  private repairPauseMs = 0;
  /**
   * A repair read failed; the next page update, or turning repairs on again,
   * tries again.
   */
  private repairWaitsForPage = false;
  /**
   * Where the running or latest repair pass is mending the chain: the page
   * and the cursor it should start from.
   */
  private repairTarget:
    | { pageIndex: number; pageParam: PageParam | null | undefined }
    | undefined;
  /**
   * The error of the pass's failed read, kept off the query until the pass
   * ends and `holdRepair` knows the chain is still broken where it failed.
   */
  private repairFailure: CombinedError | undefined;
  /** Refetches waiting in `refetchAfter` to start; repairs wait for them. */
  private waitingRefetches = 0;
  /** Whether the refetch in `refetchPromise` throws its failures. */
  private refetchThrows = false;
  /** How much of the chain the refetch in `refetchPromise` reads. */
  private refetchScope: RefetchScope = 'chain';
  /** Who started the refetch in `refetchPromise`, if it can stop waiting. */
  private refetchCaller: AbortSignal | undefined;
  /** Stops the refetch in `refetchPromise` when another takes it over. */
  private refetchRun: AbortController | undefined;
  /** The latest send of any page, one since removed included. */
  private lastSendOrder = 0;
  /** The page's latest send when the latest refetch started. */
  private refetchFrom = 0;
  /** Each pending `readSince`, judged again on every emission. */
  private readonly pageReads = new InfinitePageReads(
    this.pages,
    () => this.pageChain(),
    () => this.destroyed
  );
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
    const selection = this.selection.derive(infiniteData);
    const data = selection.data;
    let derivationError = selection.error;

    const pageResults = this.pages.map((page) =>
      page.observer.getCurrentResult()
    );
    this.noteLatestSend();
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

    const pageErrors = this.stablePageErrors(
      this.collectPageErrors(derivationError, pageResults)
    );
    const error = pageErrors[0]?.error ?? null;
    const hasNextPage =
      !this.state.paginationError &&
      !derivationError &&
      nextPageParam !== null &&
      nextPageParam !== undefined;
    const isFetching =
      pageIsFetching || this.state.fetchingNextPage || this.rereadingChain();
    const status = getQueryStatus(error, fetched);

    return {
      data,
      error,
      pageErrors,
      fetching,
      stale,
      status,
      fetchStatus: isFetching ? 'fetching' : 'idle',
      isPending: status === 'pending',
      isLoading: status === 'pending' && isFetching,
      isInitialLoading: status === 'pending' && isFetching,
      isFetching,
      isRefetching:
        this.rereadingChain() ||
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

  /** Loaded pages are being read again by a refetch or a repair. */
  private rereadingChain(): boolean {
    return this.state.refetching || this.state.repairing;
  }

  /**
   * What the cursor chain says of a read of the list (`readSince`). A chain
   * a repair is filling, will fill after its pause or is about to fill holds
   * rows on no page until the repair lands; one a failed repair left broken
   * holds them until a page update or a refetch.
   */
  private pageChain(): PageChain {
    if (
      this.state.refetching ||
      this.state.fetchingNextPage ||
      this.state.repairing ||
      this.repairPause !== undefined
    )
      return 'busy';
    if (!this.options.repairContinuations || !this.state.enabled)
      return 'settled';
    if (this.checkContinuations().kind !== 'broken') return 'settled';
    return this.repairWaitsForPage ? 'gap' : 'busy';
  }

  /** A failed read of a continuation page whose stale rows stay mounted. */
  private chainError(): CombinedError | undefined {
    return this.state.refetchError ?? this.state.repairError;
  }

  private collectPageErrors(
    derivationError: CombinedError | null,
    pageResults: readonly UrqlQueryResult<PageData, Variables>[]
  ): UrqlInfiniteQueryPageError[] {
    const errors: UrqlInfiniteQueryPageError[] = [];
    if (this.state.paginationError) {
      errors.push({
        error: this.state.paginationError,
        source:
          this.state.paginationErrorOrigin === 'background'
            ? 'background-continuation'
            : this.state.paginationErrorOrigin === 'explicit'
              ? 'continuation'
              : 'chain',
      });
    }
    if (derivationError) {
      errors.push({ error: derivationError, source: 'chain' });
    }
    for (let index = 0; index < this.pages.length; index += 1) {
      const page = this.pages[index];
      const pageErr = pageResults[index]?.error;
      if (!page || !pageErr) continue;
      errors.push({
        error: pageErr,
        source:
          page.pageIndex === 0
            ? 'first-page'
            : page.errorOrigin === 'background'
              ? 'background-continuation'
              : page.errorOrigin === 'explicit'
                ? 'continuation'
                : 'chain',
      });
    }
    const chainErr = this.chainError();
    if (chainErr) {
      errors.push({ error: chainErr, source: 'chain' });
    }
    return errors;
  }

  private stablePageErrors(
    next: UrqlInfiniteQueryPageError[]
  ): readonly UrqlInfiniteQueryPageError[] {
    if (next.length === 0) return EMPTY_PAGE_ERRORS;
    const prev = this.currentResult?.pageErrors;
    if (
      prev &&
      prev.length === next.length &&
      prev.every(
        (entry, index) =>
          entry.error === next[index]?.error &&
          entry.source === next[index]?.source
      )
    ) {
      return prev;
    }
    return next;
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
    this.selection.dispose();
    this.cancelActions();
    this.destroyPages();
    this.result.clear();
    this.pageReads.judgeAll();
  }

  readonly resetToInitialPage = (): void => {
    if (this.destroyed) return;

    this.cancelActions();
    this.destroyPages(1);
    this.setState({
      paginationError: undefined,
      paginationErrorOrigin: undefined,
    });
    this.emit();
  };

  readonly readSince = (
    order: number,
    signal?: AbortSignal
  ): Promise<'read' | 'unread'> => this.pageReads.readSince(order, signal);

  readonly fetchNextPage = (
    refetchOptions: UrqlInfiniteQueryFetchNextPageOptions = {}
  ): Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>> => {
    const { background = false, ...pageRefetchOptions } = refetchOptions;
    if (this.fetchNextPromise) {
      if (!background && this.fetchNextOrigin === 'background') {
        this.fetchNextOrigin = 'explicit';
        if (this.fetchNextSettled) {
          if (this.fetchNextTarget?.errorOrigin === 'background') {
            this.fetchNextTarget.errorOrigin = 'explicit';
            this.emit();
          } else if (
            this.state.paginationError &&
            this.state.paginationErrorOrigin === 'background'
          ) {
            this.setState({ paginationErrorOrigin: 'explicit' });
            this.emit();
          }
        }
      }
      return this.fetchNextPromise;
    }

    this.fetchNextOrigin = background ? 'background' : 'explicit';
    this.fetchNextTarget = undefined;
    this.fetchNextSettled = false;
    const signal = this.actionController.signal;
    // A repair can drop the pages a next page would follow. A failed refetch
    // belongs to whoever started it; this page still loads.
    const pending = this.refetchPromise ?? this.repairPromise;
    const action = pending
      ? afterSettled(pending, () =>
          this.runFetchNextPage(pageRefetchOptions, signal)
        )
      : this.runFetchNextPage(pageRefetchOptions, signal);
    const trackedAction = action.finally(() => {
      if (this.fetchNextPromise === trackedAction) {
        this.fetchNextPromise = undefined;
        this.fetchNextTarget = undefined;
        this.fetchNextSettled = false;
        this.repairContinuations();
      }
    });

    this.fetchNextPromise = trackedAction;

    return trackedAction;
  };

  readonly refetch = ({
    fresh = false,
    signal: caller,
    scope = 'chain',
    ...refetchOptions
  }: UrqlInfiniteQueryRefetchOptions = {}): Promise<
    InfiniteResult<PageData, Variables, PageParam, SelectedData>
  > => {
    if (caller?.aborted) return Promise.resolve(this.actionResult());
    const pending = this.refetchPromise;
    // A first-page read whose caller stopped waiting may never answer (a
    // request lost with its connection), so a fresh one takes over rather
    // than waiting behind it: its read of the first page ends the old one.
    if (
      pending &&
      fresh &&
      scope === 'first-page' &&
      this.refetchScope === 'first-page' &&
      this.refetchCaller?.aborted
    ) {
      this.refetchRun?.abort();
      this.refetchPromise = undefined;
      return this.refetch({ ...refetchOptions, scope, signal: caller });
    }
    // A caller that needs failures thrown never joins a refetch that keeps them.
    const stricter =
      refetchOptions.throwOnError === true && !this.refetchThrows;
    // Nor does one that reads the whole chain join one that may stop early.
    const wider = scope === 'chain' && this.refetchScope === 'first-page';
    if (pending && (fresh || stricter || wider))
      return this.refetchAfter(pending, { ...refetchOptions, scope }, caller);
    // One that keeps failures never inherits a strict refetch's rejection.
    if (pending)
      return this.refetchThrows && refetchOptions.throwOnError !== true
        ? afterSettled(pending, async () => this.actionResult())
        : pending;

    const pendingFetchNext = this.fetchNextPromise;
    // The refetch rebuilds the whole cursor chain, so a repair has nothing
    // left, and a Load More queued behind one goes ahead at once.
    this.stopRepair();
    // A refetch other callers join must start whatever this caller stops
    // waiting for, so one that can stop waits for Load More on its own.
    if (pendingFetchNext && caller) {
      return this.refetchAfter(
        pendingFetchNext,
        { ...refetchOptions, scope },
        caller
      );
    }
    const run = new AbortController();
    const signal = anyAbortSignal([this.actionController.signal, run.signal]);
    const action = pendingFetchNext
      ? afterSettled(pendingFetchNext, () =>
          this.runRefetch(refetchOptions, signal, scope)
        )
      : this.runRefetch(refetchOptions, signal, scope);
    const trackedAction = this.untilTakenOver(action, run.signal).finally(
      () => {
        // Also releases the listeners the run's signal keeps on the
        // action signal.
        run.abort();
        if (this.refetchPromise === trackedAction) {
          this.refetchPromise = undefined;
          this.repairContinuations();
        }
      }
    );

    this.refetchPromise = trackedAction;
    this.refetchThrows = refetchOptions.throwOnError === true;
    this.refetchScope = scope;
    this.refetchCaller = caller;
    this.refetchRun = run;

    return trackedAction;
  };

  /**
   * Settles as `action` does, or with the list as it is once another refetch
   * takes over, so whatever waits on it moves on to that one.
   */
  private async untilTakenOver(
    action: Promise<
      InfiniteResult<PageData, Variables, PageParam, SelectedData>
    >,
    takenOver: AbortSignal
  ): Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>> {
    const outcome = await ResultAsync.fromPromise(
      untilAborted(action, takenOver),
      (cause) => cause
    );
    if (outcome.isOk()) return outcome.value;
    if (takenOver.aborted) return this.actionResult();
    throw outcome.error;
  }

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
   * stop, a pagination reset) cancels it too, at once, though `pending` may
   * never settle: it then sends nothing, leaving the floor to the read a
   * reader that resumes at once sends. So does `caller` aborting. No repair
   * starts while it waits: it rebuilds the chain, unless it ends without a
   * read.
   */
  private async refetchAfter(
    pending: Promise<unknown>,
    refetchOptions: Omit<UrqlInfiniteQueryRefetchOptions, 'fresh' | 'signal'>,
    caller: AbortSignal | undefined
  ): Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>> {
    const signal = this.actionController.signal;
    this.waitingRefetches += 1;
    try {
      // Its outcome belongs to whoever started it.
      await settledUnlessAborted(pending, [signal, caller]);
    } finally {
      this.waitingRefetches -= 1;
    }
    if (signal.aborted || caller?.aborted) {
      // No refetch rebuilds the chain after all; a repair still can. The
      // repair this refetch stopped ended without a word, and a next page
      // with nothing left to read says nothing either, so the list says so.
      this.repairContinuations();
      this.emit();
      return this.actionResult();
    }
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
      // Turning repairs on again tries a failed one again, and turning them
      // off drops a pause before the next pass, which a read of the list
      // would otherwise wait out; applying the same options does neither.
      if (options.repairContinuations && !this.options.repairContinuations)
        this.repairWaitsForPage = false;
      if (!options.repairContinuations && this.options.repairContinuations) {
        clearTimeout(this.repairPause);
        this.repairPause = undefined;
        this.repairPauseMs = 0;
      }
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
          paginationErrorOrigin: undefined,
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
      this.repairContinuations();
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
    if (page === this.failedNextPage) this.failedNextPage = undefined;
    if (page === this.fetchNextTarget) this.fetchNextTarget = undefined;
    // A page discarded before the next result keeps its send counted.
    this.noteSendOf(page);
    this.detachedPages.delete(page);
    page.unsubscribe();
    page.observer.destroy();
  }

  private handlePageUpdate(page: Page<PageData, Variables, PageParam>): void {
    const result = page.observer.getCurrentResult();
    const isTarget =
      this.state.fetchingNextPage && page === this.fetchNextTarget;

    if (!result.fetching) {
      if (result.error) {
        if (isTarget) page.errorOrigin = this.fetchNextOrigin;
      } else if (result.isFetched && !result.isFetching) {
        page.errorOrigin = undefined;
        if (this.failedNextPage === page) {
          this.failedNextPage = undefined;
        }
      }
      if (isTarget && !result.isFetching) {
        this.fetchNextSettled = true;
      }
    }

    this.repairWaitsForPage = false;
    this.emit();
    this.repairContinuations();
  }

  private cancelActions(): void {
    this.actionController.abort();
    this.actionController = new AbortController();
    this.stopRepair();
    this.fetchNextPromise = undefined;
    this.fetchNextOrigin = 'explicit';
    this.fetchNextTarget = undefined;
    this.fetchNextSettled = false;
    this.refetchPromise = undefined;
    this.failedNextPage = undefined;
    this.setState({
      fetchingNextPage: false,
      refetching: false,
      refetchError: undefined,
    });
  }

  private stopRepair(): void {
    this.repairController.abort();
    this.repairController = new AbortController();
    this.repairPromise = undefined;
    clearTimeout(this.repairPause);
    this.repairPause = undefined;
    this.repairPauseMs = 0;
    this.repairWaitsForPage = false;
    this.setState({ repairing: false, repairError: undefined });
  }

  /**
   * With `repairContinuations`, reads a continuation page again from the
   * cursor the page before it now ends at. A read that moves a page's last
   * row, such as a new row pushing it onto the next page, leaves the next
   * page's saved cursor past the rows that now start it, and they would be
   * on no page. A chain that holds reads nothing, and clears the error of a
   * repair that failed before it healed.
   */
  private repairContinuations(): void {
    if (!this.options.repairContinuations && !this.state.repairError) return;
    // A refetch or next page in progress, claimed or not, or a refetch
    // waiting to start, rebuilds or extends the chain itself; the repair
    // looks again once it settles.
    if (
      this.destroyed ||
      this.state.repairing ||
      this.repairPause !== undefined ||
      this.repairWaitsForPage ||
      this.state.refetching ||
      this.state.fetchingNextPage ||
      this.fetchNextPromise ||
      this.refetchPromise ||
      this.waitingRefetches > 0
    )
      return;
    const chain = this.checkContinuations();
    if (chain.kind === 'holds' && this.state.repairError) {
      this.setState({ repairError: undefined });
      this.emit();
    }
    if (
      chain.kind !== 'broken' ||
      !this.options.repairContinuations ||
      !this.state.enabled
    )
      return;
    this.setState({ repairing: true });
    const repair = this.runRepair(this.repairController.signal);
    // A repair that needed no read has already finished and emitted. One
    // that is reading is recorded before anyone hears of it, so a next page
    // asked for meanwhile waits for it.
    if (!this.state.repairing) return;
    this.repairPromise = repair;
    this.emit();
  }

  /**
   * Whether each continuation page's cursor follows the page before it, or
   * the first one that does not. A page without rows or with an error (a
   * partial response can leave out its cursor), or a cursor that fails to
   * resolve, says nothing about the pages after it.
   */
  private checkContinuations(): ContinuationCheck<PageParam> {
    const previous: UrqlInfiniteData<PageData, PageParam> = {
      pages: [],
      pageParams: [],
    };
    for (const [pageIndex, page] of this.pages.entries()) {
      if (pageIndex > 0) {
        const next = this.resolveNextPageParam(previous);
        if (next.error) return { kind: 'unknown' };
        if (!Object.is(page.pageParam, next.pageParam))
          return { kind: 'broken', pageIndex, pageParam: next.pageParam };
      }
      const { data, error } = page.observer.getCurrentResult();
      if (data === undefined || error) return { kind: 'unknown' };
      previous.pages.push(data);
      previous.pageParams.push(page.pageParam);
    }
    return { kind: 'holds' };
  }

  /**
   * The cursor the page before `pageIndex` now ends at, when every page up to
   * it has rows and no error.
   */
  private continuationAt(pageIndex: number): PageParam | null | undefined {
    const previous = this.pages.slice(0, pageIndex);
    const clean = previous.every((page) => {
      const { data, error } = page.observer.getCurrentResult();
      return data !== undefined && !error;
    });
    if (!clean) return undefined;
    return this.resolveNextPageParam(this.successfulPages(previous)).pageParam;
  }

  private async runRepair(signal: AbortSignal): Promise<void> {
    // Started by hand, not around the pass, so a pass that reads nothing
    // still finishes before repairContinuations looks again.
    const span = Telemetry.span('urql.continuation_repair');
    const first = this.pages[0];
    const operation =
      first &&
      getOperationName(
        createRequest(this.options.query, first.variables).query
      );
    if (operation) span.setAttr('urql.repair.operation', operation);
    span.setAttr('urql.repair.pages', this.pages.length);
    span.setAttr('urql.repair.paused_ms', this.repairPauseMs);
    const counts: RepairCounts = { read: 0, dropped: 0 };
    let end: RepairPassEnd = 'stopped';
    try {
      end = await this.repairPass(signal, span, counts);
    } catch (cause) {
      if (!signal.aborted) {
        end = 'failed';
        this.repairFailure = toCombinedError(cause);
      }
    } finally {
      span.setAttr('urql.repair.pages_read', counts.read);
      span.setAttr('urql.repair.pages_dropped', counts.dropped);
      span.setAttr('urql.repair.outcome', end);
      if (end === 'failed') span.error('Continuation repair read failed');
      span.end();
      if (!signal.aborted) {
        this.repairPromise = undefined;
        this.setState({ repairing: false });
        // Decided before anyone hears the query went idle, so a listener
        // that applies options again meanwhile starts no pass. A page that
        // moved after the pass last looked found it repairing and left the
        // chain to it, so a broken chain gets another pass now.
        this.holdRepair(end);
        this.repairContinuations();
        this.emit();
      }
    }
  }

  /**
   * After a failed read, waits for a page update before trying again, unless
   * one already came: a chain no longer broken where the read failed was
   * moved since, by an update that found the pass running and left the
   * chain to it. The read is then dropped, error and all, like one whose
   * page moved while it was out, and a chain still broken is a pass a moving
   * page cut short. After such a pass, repairs after a pause, which doubles
   * while each pass is cut short, so a page that moves after every failed
   * read never sets off reads back to back. Page updates during the pause
   * start no pass: the one at its end covers them, and meanwhile the query
   * is idle, so the refresh queue and a queued next page or refetch get
   * their turn. With repairs off there is no pass to pause for.
   */
  private holdRepair(end: RepairPassEnd): void {
    if (end === 'failed') {
      const failure = this.repairFailure;
      this.repairFailure = undefined;
      const chain = this.checkContinuations();
      if (this.brokenAtRepairTarget(chain)) {
        this.setState({ repairError: failure });
        this.repairWaitsForPage = true;
      } else {
        this.setState({ repairError: undefined });
        if (chain.kind === 'broken') end = 'moved';
      }
    }
    if (
      end !== 'moved' ||
      !this.options.repairContinuations ||
      !this.state.enabled
    ) {
      this.repairPauseMs = 0;
      return;
    }
    this.repairPauseMs = Math.min(
      REPAIR_PAUSE_MAX_MS,
      Math.max(REPAIR_PAUSE_MIN_MS, this.repairPauseMs * 2)
    );
    this.repairPause = setTimeout(() => {
      this.repairPause = undefined;
      this.repairContinuations();
      // A chain that holds by now starts no pass and emits nothing; a read
      // waiting on the pause is judged again here.
      this.pageReads.judgeAll();
    }, this.repairPauseMs);
  }

  /** Whether `chain` is still broken where the latest repair pass was. */
  private brokenAtRepairTarget(chain: ContinuationCheck<PageParam>): boolean {
    const target = this.repairTarget;
    if (!target) return true;
    return (
      chain.kind === 'broken' &&
      chain.pageIndex === target.pageIndex &&
      Object.is(chain.pageParam, target.pageParam)
    );
  }

  /**
   * Replaces broken continuations in order, each once, keeping the stale
   * rows until a clean replacement lands, and drops the pages after one that
   * now ends the list. A read whose page has moved on since is dropped,
   * failed or not, and a page behind the pass that moves ends it. A failed
   * read keeps the stale page and ends the pass, leaving its error for
   * `holdRepair` to report.
   */
  private async repairPass(
    signal: AbortSignal,
    span: Span,
    counts: RepairCounts
  ): Promise<RepairPassEnd> {
    let nextIndex = 1;
    this.repairTarget = undefined;
    this.repairFailure = undefined;
    let chain = this.checkContinuations();
    while (chain.kind === 'broken') {
      if (
        signal.aborted ||
        this.destroyed ||
        !this.state.enabled ||
        !this.options.repairContinuations
      )
        return 'stopped';
      const { pageIndex, pageParam } = chain;
      if (pageIndex < nextIndex) return 'moved';
      nextIndex = pageIndex + 1;
      this.repairTarget = { pageIndex, pageParam };
      if (pageParam === null || pageParam === undefined) {
        counts.dropped += this.pages.length - pageIndex;
        this.destroyPages(pageIndex);
        this.emit();
      } else {
        const stale = this.pages[pageIndex];
        counts.read += 1;
        const outcome = await this.replacePage(
          pageIndex,
          pageParam,
          {
            requestPolicy: 'network-only',
            // The page stays subscribed after the pass ends; a request it
            // sends later joins no trace rather than this one.
            context: { [TRACE_PARENT_CONTEXT_KEY]: firstRequestIn(span) },
          },
          signal,
          {
            complete: true,
            current: () =>
              this.pages[pageIndex] === stale &&
              Object.is(this.continuationAt(pageIndex), pageParam),
          }
        );
        if (outcome.kind === 'failed') {
          this.repairFailure = outcome.error;
          return 'failed';
        }
        if (outcome.kind === 'cancelled') return 'stopped';
      }
      chain = this.checkContinuations();
    }
    if (chain.kind === 'holds') this.setState({ repairError: undefined });
    return 'done';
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

  private pruneUnreachableEmptyPages(
    keep?: Page<PageData, Variables, PageParam>
  ): void {
    for (let index = this.pages.length - 1; index > 0; index -= 1) {
      const page = this.pages[index];
      if (!page) continue;
      if (page.observer.getCurrentResult().data !== undefined) break;
      if (page === keep) continue;
      this.pages.splice(index, 1);
      this.destroyPage(page);
    }
    for (let index = 1; index < this.pages.length; index += 1) {
      const page = this.pages[index];
      if (page) page.pageIndex = index;
    }
  }

  private finishFetchNextPage(): void {
    this.fetchNextPromise = undefined;
    this.fetchNextTarget = undefined;
    this.fetchNextSettled = false;
    this.setState({ fetchingNextPage: false });
    this.emit();
    this.repairContinuations();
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
      this.fetchNextSettled = true;
      this.setState({
        paginationError: nextPage.error,
        paginationErrorOrigin: this.fetchNextOrigin,
      });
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

      this.fetchNextSettled = true;
      this.setState({
        paginationError: error,
        paginationErrorOrigin: this.fetchNextOrigin,
      });
      this.emit();

      if (refetchOptions.throwOnError) throw error;

      return this.actionResult();
    }

    this.failedNextPage = undefined;
    this.setState({
      fetchingNextPage: true,
      paginationError: undefined,
      paginationErrorOrigin: undefined,
    });
    this.emit();

    // Building the page runs the caller's variables, which can throw; the
    // finally below must still end fetchingNextPage without touching a new
    // fetch started synchronously from the idle emission.
    let finished = false;
    const finish = () => {
      if (finished) return;
      finished = true;
      this.finishFetchNextPage();
    };
    let page = existing;
    try {
      this.pruneUnreachableEmptyPages(existing);
      page ??= this.appendPage(pageParam, this.pages.length, undefined, false);
      this.fetchNextTarget = page;
      await page.observer.refetch(refetchOptions);

      if (signal.aborted) return this.actionResult();

      const error = page.observer.getCurrentResult().error;

      this.fetchNextSettled = true;
      page.errorOrigin = error ? this.fetchNextOrigin : undefined;
      this.failedNextPage = error ? page : undefined;
      finish();

      return this.actionResult();
    } catch (cause) {
      if (signal.aborted) return this.actionResult();

      this.fetchNextSettled = true;
      if (page) page.errorOrigin = this.fetchNextOrigin;
      this.failedNextPage = page;
      finish();

      throw cause;
    } finally {
      if (!signal.aborted) finish();
    }
  }

  private async runRefetch(
    refetchOptions: UrqlQueryRefetchOptions,
    signal: AbortSignal,
    scope: RefetchScope
  ): Promise<InfiniteResult<PageData, Variables, PageParam, SelectedData>> {
    // A run cancelled before it starts sends nothing: it leaves the floor
    // to the refetch that did start, perhaps one already out after it.
    if (signal.aborted || this.destroyed || !this.state.enabled) {
      return this.actionResult();
    }
    const targetPageCount = Math.max(1, this.pages.length);
    // A first-page read leaves a Load More that failed past the pages it
    // does not read as it is: the page clears it once it recovers, and goes
    // with it when the read replaces or drops the page.
    if (scope === 'chain') {
      this.failedNextPage = undefined;
      for (const page of this.pages) {
        if (page.errorOrigin === 'explicit') page.errorOrigin = undefined;
      }
    }
    this.setState({
      refetching: true,
      paginationError: undefined,
      paginationErrorOrigin: undefined,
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
          this.setState({
            paginationError: nextPage.error,
            paginationErrorOrigin: undefined,
          });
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
          // A first-page read leaves a page that still starts where it did
          // as it is, and goes on to check the pages after it. One without
          // its rows ends the read: what follows it can't be checked.
          if (scope === 'first-page') {
            if (page.observer.getCurrentResult().data === undefined) break;
            continue;
          }
          await page.observer.refetch(refetchOptions);
        } else if (
          !(await this.replaceForRefetch(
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
   * keeps the stale page, and the caller reports its error.
   */
  private async replacePage(
    pageIndex: number,
    pageParam: PageParam,
    refetchOptions: UrqlQueryRefetchOptions,
    signal: AbortSignal,
    check: ReplacementCheck = {}
  ): Promise<ReplaceOutcome> {
    const replacement = this.createPage(pageParam, pageIndex, undefined, false);
    this.detachedPages.add(replacement);
    // A cancelled action releases the detached page at once, not when its
    // network result eventually lands.
    const abort = () => this.destroyPage(replacement);
    signal.addEventListener('abort', abort, { once: true });
    let replaced = false;
    try {
      await replacement.observer.refetch(refetchOptions);
      if (signal.aborted || this.destroyed) return { kind: 'cancelled' };
      // A read for a page the chain has moved on from says nothing, even
      // when it failed.
      if (check.current && !check.current()) return { kind: 'outdated' };
      const result = replacement.observer.getCurrentResult();
      if (result.data === undefined || (check.complete && result.error))
        return { kind: 'failed', error: result.error ?? undefined };
      const stale = this.pages[pageIndex];
      this.detachedPages.delete(replacement);
      this.pages.splice(pageIndex, 1, replacement);
      if (stale) this.destroyPage(stale);
      replaced = true;
      this.emit();
      return { kind: 'replaced' };
    } finally {
      signal.removeEventListener('abort', abort);
      if (!replaced) this.destroyPage(replacement);
    }
  }

  /** Replaces a page for a refetch; a failure ends the refetch's chain. */
  private async replaceForRefetch(
    pageIndex: number,
    pageParam: PageParam,
    refetchOptions: UrqlQueryRefetchOptions,
    signal: AbortSignal
  ): Promise<boolean> {
    let outcome: ReplaceOutcome;
    try {
      outcome = await this.replacePage(
        pageIndex,
        pageParam,
        refetchOptions,
        signal
      );
    } catch (cause) {
      // A strict refetch throws before the result is read; the detached
      // page is destroyed, so the list keeps its error here.
      if (!signal.aborted && !this.destroyed)
        this.setState({ refetchError: toCombinedError(cause) });
      throw cause;
    }
    if (outcome.kind === 'failed')
      this.setState({ refetchError: outcome.error });
    return outcome.kind === 'replaced';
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
    this.pageReads.judgeAll();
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
