import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import type { InspectActivityRequest } from '@service-storage/generated/schemas/inspectActivityRequest';
import type { InspectActivityResponse } from '@service-storage/generated/schemas/inspectActivityResponse';

export type { InspectActivityRequest, InspectActivityResponse };

/** The endpoint exists only in a local debug build and always checks normal access. */
export function inspectActivity(
  request: InspectActivityRequest,
  signal: AbortSignal
) {
  return fetchWithToken<InspectActivityResponse>(
    `${SERVER_HOSTS['document-storage-service']}/debug/activity`,
    {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(request),
      signal,
      retry: { maxTries: 1 },
      errorResponseHandler: async (response) => ({
        code: 'HTTP_ERROR',
        message:
          response.status === 404
            ? 'Activity inspection requires a local debug build of the storage service.'
            : 'Activity inspection failed. Check access to the entity and try again.',
      }),
    }
  );
}
