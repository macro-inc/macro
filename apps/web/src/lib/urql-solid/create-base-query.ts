import { useFlowTrace } from '@app/observability/flow';
import { usePaneLive } from '@components/app/split-layout/pane-activity';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import {
  type Accessor,
  batch,
  createComputed,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import { createStore, produce, reconcile } from 'solid-js/store';
import { queryReadersShown } from '../graphql-cache/exchange/parked-readers';
import { crmSnapshotAuthorization } from './authorization';
import { useOptionalUrqlClient } from './context';
import type { ObserverClientOptions, UrqlObserverFactory } from './observer';
import {
  containsReactiveStore,
  supportsStoreReconciliation,
} from './reactive-selection';
import { TRACE_PARENT_CONTEXT_KEY } from './trace-parent-exchange';

/** Bridges a framework-neutral urql observer into one reactive Solid store. */
export function createBaseQuery<
  Options extends ObserverClientOptions,
  Result extends object,
>(
  getOptions: Accessor<Options>,
  createObserver: UrqlObserverFactory<Options, Result>,
  name: string
): Result {
  const providerClient = useOptionalUrqlClient();
  // A view in a parked desktop tab defers its cache rereads until it shows.
  const paneLive = usePaneLive();
  // Requests sent while the enclosing view loads join its trace, unless the
  // caller names its own parent; see traceParentExchange.
  const flow = useFlowTrace();
  const options = createMemo(() => {
    const input = getOptions();
    const next = crmSnapshotAuthorization().paused
      ? { ...input, enabled: false }
      : input;
    if (!flow || next.context?.[TRACE_PARENT_CONTEXT_KEY]) return next;
    return {
      ...next,
      context: { ...next.context, [TRACE_PARENT_CONTEXT_KEY]: flow },
    };
  });

  const client = createMemo(() => {
    const override = options().client;
    if (override) return override;
    if (providerClient) return providerClient();
    throw new Error(
      `${name} requires an UrqlProvider or a client option override`
    );
  });

  const initialOptions = untrack(options);
  const initialClient = untrack(client);

  const initialObserver = untrack(() =>
    createObserver(initialClient, initialOptions)
  );

  const [observer, setObserver] = createSignal(initialObserver, {
    equals: false,
  });

  let previous = untrack(() => initialObserver.getCurrentResult());
  // The store mutates its root; observer snapshots must remain independent.
  const [state, setState] = createStore<Result>({ ...previous });

  const result = new Proxy(state, {
    get(target, property) {
      return Reflect.get(target, property);
    },
  }) as Result;

  initialObserver.setReference?.(result);
  initialObserver.setPaneLive?.(paneLive);

  const update = (next: Result): void => {
    // Effects must see the new data and loading flags in the same update.
    batch(() =>
      untrack(() => {
        const reconciled = { ...next };
        for (const key in reconciled) {
          if (Object.is(previous[key], next[key])) {
            // reconcile unwraps its entire input before comparing it. Existing
            // store proxies let unwrap skip unchanged branches in constant time.
            reconciled[key] = state[key];
          } else if (
            key !== 'data' ||
            containsReactiveStore(next[key]) ||
            containsReactiveStore(previous[key]) ||
            !supportsStoreReconciliation(next[key]) ||
            !supportsStoreReconciliation(previous[key])
          ) {
            // Operations contain shared GraphQL documents and cached request
            // identities. Reconcile only result data; mutating metadata can
            // change an operation's name without changing its cached query text.
            setState(
              produce((draft) => {
                draft[key] = next[key];
              })
            );
            reconciled[key] = state[key];
          }
        }
        previous = next;
        const span = Telemetry.span('urql.reconcile', { sampling: 'perf' });
        try {
          setState(reconcile(reconciled));
        } finally {
          span.end();
        }
      })
    );
  };

  createComputed(() => {
    const current = observer();
    update(untrack(() => current.getCurrentResult()));
    const unsubscribe = current.subscribe(update);
    onCleanup(unsubscribe);
  });

  let firstOptionsRun = true;
  let currentClient = initialClient;
  let generation = untrack(crmSnapshotAuthorization).epoch;

  createComputed(() => {
    const nextOptions = options();
    const nextClient = client();
    const nextGeneration = crmSnapshotAuthorization().epoch;
    if (firstOptionsRun) {
      firstOptionsRun = false;
      return;
    }

    const current = untrack(observer);
    if (
      nextClient !== currentClient ||
      !cacheSessionGeneration.isCurrent(generation)
    ) {
      generation = nextGeneration;
      const replacement = untrack(() =>
        createObserver(nextClient, nextOptions)
      );
      replacement.setReference?.(result);
      replacement.setPaneLive?.(paneLive);
      currentClient = nextClient;
      setObserver(replacement);
      current.destroy();
    } else {
      untrack(() => current.setOptions(nextOptions, nextClient));
    }
  });

  createEffect(
    on(
      paneLive,
      (live) => {
        if (live) queryReadersShown();
      },
      { defer: true }
    )
  );

  onCleanup(() => {
    untrack(observer).destroy();
  });

  return result;
}
