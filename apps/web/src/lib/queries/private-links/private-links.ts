import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import {
  type CreatePrivateLinkRequest,
  privateLinksClient,
} from '@service-storage/private-links';
import { queryClient } from '../client';
import { privateLinkKeys } from './keys';

/**
 * Makes (or finds) the private link for an item and path. The server answers
 * the same token for the same item and path, so a retry never makes another.
 */
export function createPrivateLinkMutationOptions() {
  return {
    gcTime: 0,
    mutationFn: (request: CreatePrivateLinkRequest) =>
      throwOnErr(() => privateLinksClient.create(request)),
  };
}

/**
 * Runs the create mutation from an event handler or a menu action, which has
 * no component to own a mutation observer (FE-59).
 */
export async function createPrivateLink(
  request: CreatePrivateLinkRequest
): Promise<string> {
  const { token } = await queryClient
    .getMutationCache()
    .build(queryClient, createPrivateLinkMutationOptions())
    .execute(request);
  return token;
}

/** No access and an unknown token are one answer; asking again won't change it. */
function retryResolve(failureCount: number, error: Error): boolean {
  if (
    thrownResultErrorHasCode(error, 'NOT_FOUND') ||
    thrownResultErrorHasCode(error, 'UNAUTHORIZED') ||
    thrownResultErrorHasCode(error, 'FORBIDDEN')
  )
    return false;
  return failureCount < 1;
}

/**
 * Where a private link leads for the signed-in viewer. Access can change at
 * any time, so every open asks the server again and nothing is kept.
 */
export function resolvePrivateLinkQueryOptions(
  token: string | undefined,
  enabled: boolean
) {
  return {
    queryKey: privateLinkKeys.resolve(token ?? '').queryKey,
    queryFn: () => {
      if (!token) throw new Error('No private link token');
      return throwOnErr(() => privateLinksClient.resolve(token));
    },
    enabled: enabled && !!token,
    staleTime: 0,
    gcTime: 0,
    retry: retryResolve,
    throwOnError: false,
  };
}

export function isPrivateLinkNotFound(error: unknown): boolean {
  return thrownResultErrorHasCode(error, 'NOT_FOUND');
}
