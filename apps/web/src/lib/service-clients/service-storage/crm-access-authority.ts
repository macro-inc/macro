import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { createQueryKeys } from '@lukemorales/query-key-factory';
import { queryClient } from '@queries/client';
import {
  type QueryClient,
  type QueryKey,
  QueryObserver,
  type QueryObserverResult,
} from '@tanstack/query-core';
import { createSignal } from 'solid-js';
import { dssFetch } from './client';
import type { CrmMemberAccessResponse } from './generated/schemas/crmMemberAccessResponse';

export type CrmAccessState = 'pending' | 'allowed' | 'denied' | 'error';

export const crmAccessKeys = createQueryKeys('crmAccess', {
  member: (account: string) => [account],
});

const MEMORY_KEY = 'crm:access-allowed:v1';

/**
 * How long an answer stands before opening CRM, returning to the window or a
 * reconnect reads it again.
 */
const RECHECK_MS = 30_000;

/** The account whose access the server last allowed, for the next start. */
export type CrmAccessMemory = {
  allowed(account: string): boolean;
  remember(account: string, allowed: boolean): void;
};

type Options = {
  queryClient: () => QueryClient;
  fetchAccess: (signal: AbortSignal) => Promise<CrmMemberAccessResponse>;
  memory?: CrmAccessMemory;
  /** Calls `read` whenever the person comes back to this window. */
  onReturn?: (read: () => void) => void;
};

/**
 * Whether the signed-in member can use the CRM, from one plain query. It only
 * decides which CRM entry points show: the server refuses every CRM read and
 * write without access, and losing access retires nothing cached.
 */
export function createCrmAccessAuthority(options: Options) {
  const [account, setAccount] = createSignal<string>();
  const [state, setState] = createSignal<CrmAccessState>('pending');
  const [provenAccount, setProvenAccount] = createSignal<string>();
  let observer: QueryObserver<CrmMemberAccessResponse> | undefined;
  let stop: (() => void) | undefined;
  let loginEpoch = 0;
  let rememberedAt = 0;
  const allowedAgain = new Set<() => void>();

  function apply(
    target: QueryObserver<CrmMemberAccessResponse>,
    result: QueryObserverResult<CrmMemberAccessResponse>,
    member: string
  ) {
    if (observer !== target) return;
    if (result.data) {
      // Not in a team is not a denial: there is no CRM to refuse.
      const denied =
        result.data.team_id != null && result.data.allowed === false;
      // A remembered answer opens CRM at once, and stays while reads fail as
      // the mirrored policy did, but proves nothing until read.
      const read = result.dataUpdatedAt > 0;
      const wasDenied = state() === 'denied';
      setState(denied ? 'denied' : 'allowed');
      if (denied) setProvenAccount(undefined);
      else if (read) setProvenAccount(member);
      if (read && result.dataUpdatedAt !== rememberedAt) {
        rememberedAt = result.dataUpdatedAt;
        options.memory?.remember(member, !denied);
      }
      if (wasDenied && !denied) for (const listener of allowedAgain) listener();
    } else setState(result.status === 'error' ? 'error' : 'pending');
  }

  function setSession(next: string | undefined, epoch = 0) {
    if (next === account() && epoch === loginEpoch) return;
    const same = next === account();
    loginEpoch = epoch;
    // A new login of the same account reads access again.
    if (same) {
      if (observer) fireAndForget(observer.refetch(), 'crm.access.read');
      return;
    }
    stop?.();
    stop = undefined;
    observer = undefined;
    setAccount(next);
    setProvenAccount(undefined);
    setState('pending');
    if (!next) return;
    const queryKey: QueryKey = crmAccessKeys.member(next).queryKey;
    const remembered: CrmMemberAccessResponse | undefined =
      options.memory?.allowed(next)
        ? { allowed: true, team_id: null }
        : undefined;
    const target = new QueryObserver<CrmMemberAccessResponse>(
      options.queryClient(),
      {
        queryKey,
        queryFn: async ({ signal }) => {
          const access = await options.fetchAccess(signal);
          if (typeof access?.allowed !== 'boolean')
            throw new Error('Invalid CRM access response');
          return access;
        },
        initialData: remembered,
        initialDataUpdatedAt: 0,
        staleTime: RECHECK_MS,
        refetchOnWindowFocus: false,
      }
    );
    observer = target;
    apply(target, target.getCurrentResult(), next);
    stop = target.subscribe((result) => apply(target, result, next));
  }

  /** Read again as a CRM view opens, unless the last answer is recent. */
  function recheck() {
    const target = observer;
    if (!target) return;
    const result = target.getCurrentResult();
    if (result.isFetching || Date.now() - result.dataUpdatedAt < RECHECK_MS)
      return;
    fireAndForget(target.refetch(), 'crm.access.read');
  }

  // Another tab's admin change reaches this one when the person comes back.
  options.onReturn?.(recheck);

  /**
   * Read at once after the server refused a CRM read, sharing a read under
   * way: a revoke lands there before the last answer is half a minute old.
   * Settles once the answer is applied and never rejects.
   */
  async function readAfterRefusal(): Promise<void> {
    await observer?.refetch({ cancelRefetch: false });
  }

  return {
    state,
    allowed: () => state() === 'allowed',
    /** Allowed once proven for this account, through later failed reads, until a proven denial. */
    provenAllowed: () =>
      provenAccount() !== undefined && provenAccount() === account(),
    account,
    setSession,
    async refresh(): Promise<void> {
      await observer?.refetch({ throwOnError: true });
    },
    recheck,
    readAfterRefusal,
    /** Calls `listener` each time a read allows the member again after a denial. */
    onAllowedAgain(listener: () => void) {
      allowedAgain.add(listener);
      return () => {
        allowedAgain.delete(listener);
      };
    },
  };
}

/** Sign-out forgets which account this browser last allowed. */
export function forgetCrmAccess() {
  try {
    localStorage.removeItem(MEMORY_KEY);
  } catch {}
}

export const crmAccessAuthority = createCrmAccessAuthority({
  queryClient: () => queryClient,
  fetchAccess: (signal) =>
    throwOnErr(() =>
      dssFetch<CrmMemberAccessResponse>('/crm/member-access', {
        cache: 'no-store',
        signal,
      })
    ),
  // TanStack's focus refetch follows page visibility only; moving between two
  // visible windows fires just `focus`.
  onReturn: (read) => {
    if (typeof window === 'undefined') return;
    window.addEventListener('focus', read);
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') read();
    });
  },
  memory: {
    allowed: (account) => {
      try {
        return localStorage.getItem(MEMORY_KEY) === account;
      } catch {
        return false;
      }
    },
    remember: (account, allowed) => {
      try {
        if (allowed) localStorage.setItem(MEMORY_KEY, account);
        else localStorage.removeItem(MEMORY_KEY);
      } catch {}
    },
  },
});
/** Entry points keep their existing behavior until access is proven denied. */
export const crmAccessAllowed = () => crmAccessAuthority.state() !== 'denied';
export const crmAccessState = crmAccessAuthority.state;
export const setCrmAccessAccount = crmAccessAuthority.setSession;
