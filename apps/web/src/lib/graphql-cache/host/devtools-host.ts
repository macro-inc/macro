import { devtoolsActive, devtoolsEvent, type Json } from '@app/lib/devtools';
import type { CacheHost } from './types';

/** The devtools source that the cache reports to. */
export const CACHE_SOURCE = 'cache';

/** Characters of a failed call's error message that its event keeps. */
const ERROR_CHARS = 200;

/**
 * What a call's event says besides its timing: the GraphQL operation or
 * fragment it names and how many keys it took. Never variables, keys or data.
 */
type CallDetail = { operation?: string; count?: number };

type DetailOf<Method> = Method extends
  | ((...args: infer Args) => unknown)
  | undefined
  ? (...args: Args) => CallDetail
  : never;

const noDetail = (): CallDetail => ({});
const operationOf = (args: { operationName?: string }): CallDetail => ({
  operation: args.operationName,
});
const keyCount = (keys: readonly string[]): CallDetail => ({
  count: keys.length,
});

/**
 * The methods that report a `call` event: every read, write, invalidation and
 * mutation-queue call. The inspection methods and the revision reads are
 * left out: devtools itself calls them to show the cache.
 */
const RECORDED = {
  readQuery: operationOf,
  watchQuery: operationOf,
  readRecordsByKeys: (args) => ({
    operation: args.fragmentName,
    count: args.keys.length,
  }),
  search: noDetail,
  entityFilter: noDetail,
  calendarRange: noDetail,
  writeQuery: operationOf,
  hydrateQuery: operationOf,
  calendarCommit: noDetail,
  clear: noDetail,
  invalidate: keyCount,
  deleteRecords: keyCount,
  enqueueOptimisticMutation: operationOf,
  claimNextMutation: noDetail,
  deferOptimisticWrite: noDetail,
  commitOptimisticWrite: (_transactionId, _claim, args) => operationOf(args),
  rollbackOptimisticWrite: noDetail,
} satisfies { [Method in keyof CacheHost]?: DetailOf<CacheHost[Method]> };

/** Runs `call` and reports how long it took and whether it failed. */
async function recordCall<Result>(
  method: string,
  { operation, count }: CallDetail,
  call: () => Promise<Result>
): Promise<Result> {
  const startedAt = performance.now();
  const data: { [key: string]: Json } = { method };
  if (operation !== undefined) data.operation = operation;
  if (count !== undefined) data.count = count;
  const report = (ok: boolean) => {
    data.ms = Math.round((performance.now() - startedAt) * 10) / 10;
    data.ok = ok;
    devtoolsEvent(CACHE_SOURCE, 'call', data, ok ? 'info' : 'error');
  };

  try {
    const result = await call();
    report(true);
    return result;
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    data.error = message.slice(0, ERROR_CHARS);
    report(false);
    throw error;
  }
}

/**
 * Wraps a host so that devtools sees its calls: each call of a `RECORDED`
 * method reports one `call` event to the `cache` source, with the method, its
 * duration and whether it failed. While devtools is off a call goes straight
 * to the wrapped host.
 *
 * Every other member is the wrapped host's own, read on each access, so its
 * capabilities and optional methods stay as that host has them.
 */
export function createDevtoolsCacheHost(inner: CacheHost): CacheHost {
  return new Proxy(inner, {
    get(target, key) {
      const member: unknown = Reflect.get(target, key);
      if (typeof member !== 'function' || !Object.hasOwn(RECORDED, key))
        return member;

      const detail: (...args: never[]) => CallDetail =
        RECORDED[key as keyof typeof RECORDED];
      return (...args: never[]) => {
        const call = (): Promise<unknown> => member.apply(target, args);
        return devtoolsActive()
          ? recordCall(String(key), detail(...args), call)
          : call();
      };
    },
  });
}
