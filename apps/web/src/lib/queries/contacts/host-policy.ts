import type { PeopleScope } from '@graphql-cache/people/generated';
import type { PeopleCache } from '@graphql-cache/people/host';

/** The first people policy that reads a list order (`listPriority` / `onlyListed`). */
export const LIST_ORDER_POLICY_VERSION = 7;

/** The first people policy that supports `PeopleMode::EmailRecipient` and
 * optional `PersonFacts.emailFrecencyMs`. Older native builds (policy 5-8)
 * reject unknown fields on `PersonFacts` and unknown mode values. */
export const EMAIL_RECIPIENT_POLICY_VERSION = 9;

type PeopleHostIdentity = Pick<PeopleCache, 'context' | 'update'>;
type ProbeablePeopleHost = PeopleHostIdentity &
  Partial<Pick<PeopleCache, 'search'>>;

/** The people policy each cache host last answered a search with. A page's
 * host keeps its policy for the life of the page. */
const answeredPolicies = new WeakMap<PeopleHostIdentity, number>();
const inflightProbes = new WeakMap<
  PeopleHostIdentity,
  Promise<number | undefined>
>();

export function knownPeoplePolicy(
  people: PeopleHostIdentity
): number | undefined {
  return answeredPolicies.get(people);
}

export function recordPeoplePolicy(
  people: PeopleHostIdentity,
  version: number
): void {
  answeredPolicies.set(people, version);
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
        answeredPolicies.set(people, result.policyVersion);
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
