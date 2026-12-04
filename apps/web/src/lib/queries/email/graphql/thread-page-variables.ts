import { DEFAULT_THREAD_MESSAGES_LIMIT } from '@core/constant/pagination';
import type { EmailThreadPageQueryVariables } from '@service-storage/graphql/generated/graphql';

/**
 * The thread view's `EmailThreadPage` variables. They key its cached pages, so
 * every write meant for a page the view reads takes them from here.
 */
export function emailThreadPageVariables(
  threadId: string,
  offset = 0
): EmailThreadPageQueryVariables {
  return { threadId, offset, limit: DEFAULT_THREAD_MESSAGES_LIMIT };
}
