import { useThreadReadReceiptsQuery } from '@queries/email/read-receipts';
import { queryReadyGate } from '@queries/gate';
import type { Accessor } from 'solid-js';
import type { EmailMessage } from '../email-message/core/email-message';
import type { ReadReceipt } from '../email-message/core/read-receipt';

/** Looks up receipts allowed by current thread access. Never suspends: the
 * thread renders without receipts until they load. */
export function createThreadReadReceipts(threadId: Accessor<string>) {
  const query = useThreadReadReceiptsQuery(threadId, () => true);
  return (message: EmailMessage): ReadReceipt | undefined => {
    if (query.isError || !queryReadyGate(query)) return undefined;
    const receipt = query.data[message.db_id];
    if (!receipt) return undefined;
    return {
      openCount: receipt.open_count,
      firstOpenedAt: receipt.first_opened_at ?? undefined,
      lastOpenedAt: receipt.last_opened_at ?? undefined,
      historicalOpenCount: receipt.historical_open_count,
    };
  };
}
