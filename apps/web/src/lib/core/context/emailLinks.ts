import { useEmailLinksQuery } from '@queries/email/link';
import { queryReadyGate } from '@queries/gate';
import type { Link } from '@service-email/generated/schemas';
import { type Accessor, createMemo } from 'solid-js';
import { macroIdToEmail, tryMacroId } from '../user/macroId';
import { createAssertedContextProvider } from './createContext';
import { useIsAuthenticated } from './user';

const EMPTY_LINKS: Link[] = [];

type EmailLinksContextValue = {
  links: Accessor<Link[]>;
  /** The viewer's inbox ids once the links read answers; `undefined` until
   * then, so a caller can tell inboxes still loading from no inboxes. */
  linkIds: Accessor<readonly string[] | undefined>;
  isConnectedSecondaryInbox: (id: string | undefined | null) => boolean;
};

/**
 * Owns app-wide email-link identity metadata used by shared UI such as avatars.
 * Feature screens that need query status or refetch controls keep their own
 * query observer.
 */
export const [EmailLinksContextProvider, useEmailLinksContext] =
  createAssertedContextProvider(
    'EmailLinksContext',
    (): EmailLinksContextValue => {
      const isAuthenticated = useIsAuthenticated();
      const linksQuery = useEmailLinksQuery(() => isAuthenticated() === true);

      // Inbox attribution is optional. Its REST request must not suspend
      // cached email rows or avatars during a cold offline launch.
      const answered = (): Link[] | undefined =>
        isAuthenticated() === true && queryReadyGate(linksQuery)
          ? linksQuery.data.links
          : undefined;
      const links = (): Link[] => answered() ?? EMPTY_LINKS;
      const linkIds = () => answered()?.map((link) => link.id);

      const secondaryInboxEmails = createMemo(() => {
        const emails = new Set<string>();
        for (const link of links()) {
          if (!link.is_primary) {
            emails.add(link.email_address.toLowerCase());
          }
        }
        return emails;
      });

      const isConnectedSecondaryInbox = (
        id: string | undefined | null
      ): boolean => {
        if (!id) return false;
        const macroId = tryMacroId(id);
        if (!macroId) return false;
        return secondaryInboxEmails().has(
          macroIdToEmail(macroId).toLowerCase()
        );
      };

      return { links, linkIds, isConnectedSecondaryInbox };
    }
  );
