import { fireAndForget } from '@core/util/fireAndForget';
import {
  isPrivateLinkNotFound,
  resolvePrivateLinkQueryOptions,
} from '@queries/private-links/private-links';
import { useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import type { PrivateLinkResolution } from '../context/contracts';
import { isPrivateLinkToken } from '../core/private-link';

/**
 * Where a private link leads, asked only once sign-in is confirmed. A
 * malformed token is no link at all, which reads as no access.
 */
export function createPrivateLinkResolution(
  token: Accessor<string>,
  authenticated: Accessor<boolean | undefined>
): { resolution: Accessor<PrivateLinkResolution>; retry: () => void } {
  const validToken = () => (isPrivateLinkToken(token()) ? token() : undefined);
  const query = useQuery(() =>
    resolvePrivateLinkQueryOptions(validToken(), authenticated() === true)
  );

  const resolution = (): PrivateLinkResolution => {
    if (!validToken()) return { status: 'not-found' };
    if (query.isSuccess) return { status: 'resolved', path: query.data.path };
    if (query.isError) {
      return isPrivateLinkNotFound(query.error)
        ? { status: 'not-found' }
        : { status: 'failed' };
    }
    return { status: 'pending' };
  };

  return {
    resolution,
    retry: () => fireAndForget(query.refetch(), 'private-link'),
  };
}
