import { thrownResultErrorHasCode } from '@core/util/result';
import type { CrmRecordDependencies } from './dependencies';

/**
 * Reads a record and reports a refusal to `deps`, failing once access is read
 * again. A member whose CRM access was just revoked gets 401 on a record read,
 * as for a private record, while the access answer may still be up to half a
 * minute old.
 */
export async function readRecord<T>(
  deps: CrmRecordDependencies,
  read: () => Promise<T>
): Promise<T> {
  try {
    return await read();
  } catch (error) {
    if (
      thrownResultErrorHasCode(error, 'UNAUTHORIZED') ||
      thrownResultErrorHasCode(error, 'FORBIDDEN')
    )
      await deps.onReadRefused?.();
    throw error;
  }
}
