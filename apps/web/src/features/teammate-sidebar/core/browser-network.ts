import type {
  BrowserNetworkEvent,
  ProxyCountry,
} from '@service-agent-harness/generated/schemas';
import { match } from 'ts-pattern';

/** Why a teammate's browser reaches the web from its computer's own address. */
export type DirectReason =
  | 'noResidentialIp'
  | 'unreachable'
  | 'probeFailed'
  | 'forwarderExited';

/** How a teammate's browser reaches the web now, from its latest change. */
export type BrowserNetworkState =
  | { kind: 'residential'; country: ProxyCountry | null }
  | { kind: 'direct'; reason: DirectReason | null };

/**
 * The browser's network from its changes, newest first: residential after a
 * lease, a move or a return to its lease (in the country of the latest lease
 * or move among them), direct after a fallback or a released lease.
 * `undefined` before its first change.
 */
export function browserNetworkState(
  events: BrowserNetworkEvent[]
): BrowserNetworkState | undefined {
  const [latest] = events;
  if (!latest) return undefined;
  return match(latest.kind)
    .returnType<BrowserNetworkState>()
    .with('leased', 'moved', 'resumed', () => ({
      kind: 'residential',
      country:
        events.find(
          (event) =>
            (event.kind === 'leased' || event.kind === 'moved') && event.country
        )?.country ?? null,
    }))
    .with('direct', () => ({
      kind: 'direct',
      reason: match(latest.reason ?? null)
        .returnType<DirectReason | null>()
        .with('none_free', () => 'noResidentialIp')
        .with('unreachable', () => 'unreachable')
        .with('probe_failed', () => 'probeFailed')
        .with('forwarder_exited', () => 'forwarderExited')
        .otherwise(() => null),
    }))
    .with('released', () => ({ kind: 'direct', reason: null }))
    .exhaustive();
}
