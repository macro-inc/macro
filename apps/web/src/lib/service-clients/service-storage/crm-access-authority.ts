import { fireAndForget } from '@core/util/fireAndForget';
import { isTauri } from '@core/util/platform';
import { sleep } from '@core/util/sleep';
import {
  type CacheAuthority,
  type CacheAuthorityHost,
  StaleCacheAuthorityError,
} from '@graphql-cache/authority';
import { type CacheSession, cacheSession } from '@graphql-cache/cache-session';
import { startupAuthorityHint } from '@graphql-cache/generation-mirror';
import { Telemetry } from '@macro-inc/observability';
import { createSignal } from 'solid-js';

export type CrmAccessState = 'pending' | 'allowed' | 'denied' | 'error';
export type CrmAccessProof = {
  policy: string;
  visibilityRevision?: number | null;
};
type Options = {
  session: CacheSession;
  hint?: CacheAuthority;
  earlyProof?: boolean;
  fetchProof: (timeoutMs: number) => Promise<CrmAccessProof | string>;
};

export function isCrmPolicy(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    /^(none|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}:(allowed|denied))$/.test(
      value
    )
  );
}

function normalizeCrmProof(value: CrmAccessProof | string): {
  policy: string;
  visibilityRevision: number | null;
} {
  if (typeof value === 'string') {
    if (!isCrmPolicy(value)) throw new Error('Invalid CRM access policy');
    return { policy: value, visibilityRevision: null };
  }
  if (!isCrmPolicy(value?.policy)) throw new Error('Invalid CRM access policy');
  const rev = value.visibilityRevision ?? null;
  if (
    rev !== null &&
    (typeof rev !== 'number' || !Number.isSafeInteger(rev) || rev < 0)
  )
    throw new Error('Invalid CRM access policy');
  return {
    policy: value.policy,
    visibilityRevision: value.policy.endsWith(':allowed') ? rev : null,
  };
}

/** Detect rare access transitions; ordinary requests and cache reads never await this. */
export function createCrmAccessAuthority(options: Options) {
  const { session } = options;
  const [state, setAccessState] = createSignal<CrmAccessState>('pending');
  // The account whose access was last proven allowed. A re-check that is
  // pending or fails keeps it; only a proven denial or another account ends it.
  const [provenAccount, setProvenAccount] = createSignal<string>();
  let pending: Promise<void> | undefined;
  let earlyProofStarted = false;
  let earlyAccess: 'allowed' | 'denied' | undefined;
  // A server denial remains authoritative if writing its durable marker fails,
  // or if the owner that recorded it is replaced by one that has not. It is
  // bound to that owner and generation: another read of the same baseline
  // cannot reopen CRM, and only a committed grant, a newer generation of the
  // same owner or a new login supersedes it.
  let deniedProof:
    | { owner: CacheAuthorityHost; generation: string }
    | undefined;
  let ownerDropsVisibilityRevision: CacheAuthorityHost | undefined;

  function setState(next: CrmAccessState) {
    setAccessState(next);
    if (next === 'allowed') setProvenAccount(session.account());
    else if (next === 'denied') setProvenAccount(undefined);
  }

  session.attach({
    observed(next, previous) {
      const account = session.account();
      if (
        deniedProof?.owner === session.owner() &&
        deniedProof.generation !== next.generation
      )
        deniedProof = undefined;
      if (
        (next.account !== null && next.account !== account) ||
        (previous && previous.generation !== next.generation) ||
        (next.policy !== null && (!next.ready || earlyAccess === 'allowed'))
      )
        earlyAccess = undefined;
      if (next.account != null && next.account !== account) setState('pending');
      else if (isCrmPolicy(next.policy)) {
        if (deniedProof || next.policy.endsWith(':denied')) setState('denied');
        else setState(next.ready ? (earlyAccess ?? 'allowed') : 'pending');
      } else setState(deniedProof ? 'denied' : (earlyAccess ?? 'pending'));
    },
    retirement(previous, next) {
      const teamChanged =
        previous?.policy != null &&
        previous.policy !== 'none' &&
        previous.policy.split(':')[0] !== next.policy?.split(':')[0];
      return teamChanged || next.policy?.endsWith(':denied')
        ? 'permission'
        : undefined;
    },
    sessionChanged(sameAccount) {
      if (!sameAccount) setProvenAccount(undefined);
      if (earlyAccess) setState('pending');
      earlyAccess = undefined;
      deniedProof = undefined;
      pending = undefined;
      if (sameAccount) return;
      // The matching ready allowed hint opens UI only. Fresh server reads still
      // enforce access and copied writes remain fenced by the shared owner.
      const next = session.account();
      const hint =
        session.observed() ??
        (!session.initialized() ? options.hint : undefined);
      const hintedAllowed =
        next !== undefined &&
        hint?.account === next &&
        hint.ready &&
        isCrmPolicy(hint.policy) &&
        !hint.policy.endsWith(':denied');
      const hintedDenied =
        next !== undefined &&
        hint?.account === next &&
        hint.policy?.endsWith(':denied');
      setState(hintedDenied ? 'denied' : hintedAllowed ? 'allowed' : 'pending');
    },
    hostChanged() {
      ownerDropsVisibilityRevision = undefined;
      if (earlyAccess) setState('pending');
      earlyAccess = undefined;
      pending = undefined;
      if (session.account()) fireAndForget(refresh(), 'crm.access.host');
    },
  });

  function refresh(): Promise<void> {
    if (pending) return pending;
    const expectedAccount = session.account();
    if (!expectedAccount) return Promise.resolve();
    if (state() === 'error') setState('pending');
    const captured = session.token();
    const target = session.owner();
    const current = () =>
      captured === session.token() &&
      target === session.owner() &&
      expectedAccount === session.account();
    if (
      options.earlyProof &&
      !earlyProofStarted &&
      !options.hint &&
      !session.initialized() &&
      !session.observed() &&
      !target.snapshot()
    ) {
      earlyProofStarted = true;
      const version = session.version();
      // This response opens UI only; it cannot borrow a generation learned
      // after dispatch. The normal proof below commits under the owner's CAS.
      fireAndForget(
        Telemetry.span('crm.access.startup_hint', async () => {
          const proof = normalizeCrmProof(await options.fetchProof(3_000));
          if (!current() || version !== session.version()) return;
          earlyAccess = proof.policy.endsWith(':denied') ? 'denied' : 'allowed';
          setState(earlyAccess);
        }),
        'crm.access.startup_hint'
      );
    }
    const work = Telemetry.span('crm.access.refresh', async (span) => {
      for (let attempt = 0; ; attempt++) {
        try {
          let before = await span.span('crm.access.current', () =>
            target.current()
          );
          if (!current()) return;
          span.run(() => session.observe(before, true));
          const bindAccount = session.bindAccount;
          if (before.account !== expectedAccount && bindAccount) {
            await span.span('crm.access.bind_account', () =>
              bindAccount(target, before.generation, expectedAccount)
            );
            before = await span.span('crm.access.current', () =>
              target.current()
            );
            if (!current()) return;
            span.run(() => session.observe(before, true));
          }
          const rawProof = await span.span('crm.access.proof', () =>
            options.fetchProof(attempt === 0 ? 15_000 : 3_000)
          );
          if (!current()) return;
          const { policy, visibilityRevision } = normalizeCrmProof(rawProof);
          const observed = session.observed();
          if (
            observed &&
            observed.generation !== before.generation &&
            !session.retiredWhilePaused(before.generation)
          )
            throw new StaleCacheAuthorityError();
          earlyAccess = undefined;
          // A proven denial hides entry points even if local disk cleanup fails.
          const denied = policy.endsWith(':denied');
          const newlyDenied =
            denied &&
            !(
              deniedProof?.owner === target &&
              deniedProof.generation === before.generation
            );
          if (denied) {
            deniedProof = { owner: target, generation: before.generation };
            setState('denied');
          }
          const result = await span.span('crm.access.transition', async () => {
            try {
              return visibilityRevision == null
                ? await target.transition(before.generation, policy)
                : await target.transition(
                    before.generation,
                    policy,
                    visibilityRevision
                  );
            } catch (error) {
              // Without the owner's durable marker, retire this page's own
              // copies once for the baseline the denial was proven against.
              // A moved owner is proven again against its new baseline.
              if (
                newlyDenied &&
                current() &&
                session.observed()?.generation === before.generation &&
                !(error instanceof StaleCacheAuthorityError)
              )
                session.retire('permission', before.generation);
              throw error;
            }
          });
          if (!current()) return;
          if (visibilityRevision != null) {
            ownerDropsVisibilityRevision =
              result.authority.visibilityRevision == null ? target : undefined;
          }
          deniedProof = denied
            ? { owner: target, generation: result.authority.generation }
            : undefined;
          session.confirm(result.authority.generation);
          span.run(() => session.observe(result.authority));
          await session.retiring();
          return;
        } catch (error) {
          if (!current()) return;
          if (
            attempt === 1 ||
            !(
              error instanceof TypeError ||
              error instanceof StaleCacheAuthorityError
            )
          )
            throw error;
          if (error instanceof TypeError) await sleep(250);
          if (!current()) return;
        }
      }
    })
      .catch((error: unknown) => {
        if (current() && state() === 'pending') setState('error');
        throw error;
      })
      .finally(() => {
        if (pending === work) pending = undefined;
      });
    pending = work;
    return work;
  }

  return {
    state,
    allowed: () => state() === 'allowed',
    /** Allowed once proven for this account, through later re-checks, until a proven denial. */
    provenAllowed: () => provenAccount() !== undefined,
    account: session.account,
    carriesVisibilityRevision: () =>
      session.owner() !== ownerDropsVisibilityRevision,
    snapshot: session.snapshot,
    refresh,
  };
}

type CrmAccessConfig = Pick<Options, 'fetchProof'>;
let configured: CrmAccessConfig = {
  fetchProof: async () => {
    throw new Error('CRM permission endpoint is unavailable');
  },
};
// Native CRM email lists can restore from native Soup persistence independently
// of owner startup.
// Web's persisted CRM reads observe the owner before their ready handshake.
const allowEarlyAccess = !isTauri();
export const crmAccessAuthority = createCrmAccessAuthority({
  session: cacheSession,
  hint: allowEarlyAccess ? startupAuthorityHint : undefined,
  earlyProof: allowEarlyAccess,
  fetchProof: (timeoutMs) => configured.fetchProof(timeoutMs),
});
/** Entry points keep their existing behavior until access is proven denied. */
export const crmAccessAllowed = () => crmAccessAuthority.state() !== 'denied';
export const crmAccessState = crmAccessAuthority.state;
export function configureCrmAccessAuthority(options: CrmAccessConfig) {
  configured = options;
}
