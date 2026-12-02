import { catchToResult } from '@core/util/result';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import { buildGraphqlEntitiesSoupInput } from '@queries/soup/graphql/entity-input';
import { TaskDependencyAccessDocument } from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { type Accessor, createMemo, createSignal, onCleanup } from 'solid-js';

const ACCESS_BATCH_SIZE = 32;

/** Reads only displayed task IDs; absence and failures never grant access. */
export function createTaskDependencyEditAccess(
  account: Accessor<string | undefined>
) {
  const [baseline, setBaseline] = createSignal(0);
  const stopBaseline = cacheSessionGeneration.onBaseline(() =>
    setBaseline((value) => value + 1)
  );
  let revision = 0;
  const scope = createMemo(() => {
    baseline();
    revision += 1;
    return JSON.stringify([
      account(),
      cacheSessionGeneration.state().epoch,
      revision,
    ]);
  });
  const [answer, setAnswer] = createSignal({
    scope: '',
    permissions: {} as Record<string, boolean>,
  });
  let pendingScope = '';
  let pending = new Set<string>();
  let disposed = false;
  let queue = { scope: '', tail: Promise.resolve() };
  onCleanup(() => {
    disposed = true;
    stopBaseline();
  });

  const isEditable = (id: string) =>
    answer().scope === scope() && answer().permissions[id] === true;

  const check = async (ids: readonly string[]) => {
    const requestedScope = scope();
    const generation = cacheSessionGeneration.capture();
    const isCurrent = () =>
      !disposed &&
      scope() === requestedScope &&
      cacheSessionGeneration.isCurrent(generation);
    if (!account() || !cacheSessionGeneration.isCurrent(generation)) return;
    if (pendingScope !== requestedScope) {
      pendingScope = requestedScope;
      pending = new Set<string>();
    }
    const known = answer().scope === requestedScope ? answer().permissions : {};
    const missing = [...new Set(ids)].filter(
      (id) => !Object.hasOwn(known, id) && !pending.has(id)
    );
    for (const id of missing) pending.add(id);

    if (missing.length === 0) return;
    if (queue.scope !== requestedScope) {
      queue = { scope: requestedScope, tail: Promise.resolve() };
    }
    const previous = queue.tail;
    let finish: () => void = () => {};
    queue.tail = new Promise<void>((resolve) => {
      finish = resolve;
    });
    const trace = Telemetry.captureContext();

    // Serialize overlapping windows in this picker and account snapshot.
    // A new account gets a separate queue instead of waiting for stale reads.
    try {
      await previous;
      for (
        let offset = 0;
        offset < missing.length;
        offset += ACCESS_BATCH_SIZE
      ) {
        if (!isCurrent()) return;
        const batch = missing.slice(offset, offset + ACCESS_BATCH_SIZE);
        const input = buildGraphqlEntitiesSoupInput(
          batch.map((entityId) => ({ entityType: 'DOCUMENT', entityId }))
        );
        if (!input) continue;
        // Retry once so a transient read failure does not leave editable choices hidden.
        for (let attempt = 0; attempt < 2; attempt += 1) {
          if (!isCurrent()) return;
          const result = await catchToResult(() =>
            trace.run(() =>
              getGraphqlSoupClient()
                .query(
                  TaskDependencyAccessDocument,
                  { input },
                  { requestPolicy: 'network-only' }
                )
                .toPromise()
            )
          );
          if (!isCurrent()) return;
          if (result.isErr() || result.value.error || !result.value.data?.user)
            continue;

          const permissions: Record<string, boolean> = {};
          for (const id of batch) permissions[id] = false;
          for (const item of result.value.data.user.soup.items) {
            if (
              item.__typename !== 'GraphqlSoupDocument' ||
              !Object.hasOwn(permissions, item.id)
            )
              continue;
            permissions[item.id] =
              item.viewerPermission?.__typename ===
                'GraphqlAccessLevelPermission' &&
              (item.viewerPermission.accessLevel === 'EDIT' ||
                item.viewerPermission.accessLevel === 'OWNER');
          }
          setAnswer((answer) => ({
            scope: requestedScope,
            permissions: {
              ...(answer.scope === requestedScope ? answer.permissions : {}),
              ...permissions,
            },
          }));
          break;
        }
      }
    } finally {
      if (pendingScope === requestedScope) {
        for (const id of missing) pending.delete(id);
      }
      finish();
    }
  };

  return { scope, check, isEligible: isEditable };
}
