import type { PeopleScope } from '@graphql-cache/people/generated';
import type { PeopleCache } from '@graphql-cache/people/host';

/** The first people policy that reads a list order (`listPriority` / `onlyListed`). */
export const LIST_ORDER_POLICY_VERSION = 7;

/** The first people policy that supports unified people ranking options
 * (`affinityProfile`, `matchLocalPart`, `excludeAutomated`) on `PeopleSearch`
 * and optional `macroFrecencyMs` / `emailFrecencyMs` on `PersonFacts`. Older
 * native builds (policy 5-8) reject unknown fields on strict request structs. */
export const UNIFIED_PEOPLE_POLICY_VERSION = 9;

/** Oldest reference-resolution policy accepted for base requests (without
 * `matchLocalPart`). */
export const MIN_REFERENCE_POLICY_VERSION = 4;

/** First reference-resolution policy that accepts `matchLocalPart: true` on
 * `PeopleReferenceRequest`. Policy-4 native hosts reject unknown fields. */
export const LOCAL_PART_REFERENCE_POLICY_VERSION = 5;

type PeopleHostIdentity = Pick<PeopleCache, 'context' | 'update'>;
type ReferenceHostIdentity = Pick<PeopleCache, 'resolveReferences'>;
type ProbeablePeopleHost = PeopleHostIdentity &
  Partial<Pick<PeopleCache, 'search'>>;

/** The people policy each cache host last answered a search with. A page's
 * host keeps its policy for the life of the page. */
const answeredPolicies = new WeakMap<PeopleHostIdentity, number>();
const answeredReferencePolicies = new WeakMap<ReferenceHostIdentity, number>();
const policyListeners = new WeakMap<
  PeopleHostIdentity,
  Set<(version: number) => void>
>();
const inflightProbes = new WeakMap<
  PeopleHostIdentity,
  Promise<number | undefined>
>();

export function knownPeoplePolicy(
  people: PeopleHostIdentity
): number | undefined {
  return answeredPolicies.get(people);
}

export function subscribePeoplePolicy(
  people: PeopleHostIdentity,
  listener: (version: number) => void
): () => void {
  let listeners = policyListeners.get(people);
  if (!listeners) {
    listeners = new Set();
    policyListeners.set(people, listeners);
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0 && policyListeners.get(people) === listeners)
      policyListeners.delete(people);
  };
}

export function recordPeoplePolicy(
  people: PeopleHostIdentity,
  version: number
): void {
  if (answeredPolicies.get(people) === version) return;
  answeredPolicies.set(people, version);
  const listeners = policyListeners.get(people);
  if (listeners) {
    for (const listener of [...listeners]) listener(version);
  }
}

export function knownReferencePolicy(
  people: ReferenceHostIdentity
): number | undefined {
  return answeredReferencePolicies.get(people);
}

export function recordReferencePolicy(
  people: ReferenceHostIdentity,
  version: number
): void {
  answeredReferencePolicies.set(people, version);
}

/** Probe an already-ready cache host's policy version with a minimal 1-row
 * policy-5-compatible search so `ContactContextPublisher` can safely gate
 * `emailFrecencyMs` on hosts that accept policy >= 9. */
export function probePeoplePolicy(
  people: ProbeablePeopleHost,
  scope: PeopleScope
): Promise<number | undefined> {
  const known = answeredPolicies.get(people);
  if (known !== undefined) return Promise.resolve(known);
  const search = people.search;
  if (!search) return Promise.resolve(undefined);
  const pending = inflightProbes.get(people);
  if (pending) return pending;
  const probe = (async () => {
    try {
      const result = await search({
        scope,
        mode: 'recipient',
        query: '',
        excluded: [],
        senderDomain: null,
        limit: 1,
        nowMs: Date.now(),
      });
      if (result.kind === 'page') {
        recordPeoplePolicy(people, result.policyVersion);
        return result.policyVersion;
      }
      return undefined;
    } catch {
      return undefined;
    } finally {
      inflightProbes.delete(people);
    }
  })();
  inflightProbes.set(people, probe);
  return probe;
}
