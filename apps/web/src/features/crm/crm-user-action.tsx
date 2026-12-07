import { useCrmContactByEmailQuery } from '@app/features/crm/record-adapter';
import { useSplitLayout } from '@components/app/split-layout/layout';
import type { UserCardAction } from '@core/component/userCardActions';
import { openExternalUrl } from '@core/util/url';
import WideContact from '@icon/system/regular/address-book.svg';
import OpenExternal from '@icon/system/regular/arrow-square-out.svg';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import type { Accessor } from 'solid-js';

/**
 * A CRM contact's actions on a user card: Open contact, then Open LinkedIn
 * when the contact has a LinkedIn profile. Both need a contact the viewer can
 * open, so members without CRM access get neither.
 */
export function createCrmUserCardActions(
  email: Accessor<string | undefined>
): Accessor<UserCardAction[]> {
  const { openWithSplit } = useSplitLayout();
  const currentTeamQuery = useCurrentTeamQuery(crmAccessAllowed);
  // Guarded reads: an unguarded `data` suspends whoever renders the card, and
  // a card that suspends takes its hover surface or sheet down with it.
  const team = () =>
    currentTeamQuery.isSuccess ? currentTeamQuery.data?.team : undefined;
  const crmEnabled = () => crmAccessAllowed() && !!team();
  const contactQuery = useCrmContactByEmailQuery(
    () => team()?.id ?? '',
    () => email() ?? '',
    crmEnabled
  );
  const crmContact = () =>
    crmEnabled() && contactQuery.isSuccess ? contactQuery.data : undefined;

  const openContact = (event: MouseEvent, contactId: string) => {
    event.preventDefault();
    event.stopPropagation();
    openWithSplit(
      { type: 'contact', id: contactId },
      { preferNewSplit: event.shiftKey, reopen: 'latest' }
    );
  };

  return () => {
    const contact = crmContact();
    if (!contact) return [];
    const actions: UserCardAction[] = [
      {
        id: 'open-contact',
        label: 'Open contact',
        icon: WideContact,
        onSelect: (event) => openContact(event, contact.id),
      },
    ];
    const linkedinUrl = contact.linkedinUrl;
    if (linkedinUrl) {
      actions.push({
        id: 'open-linkedin',
        label: 'Open LinkedIn',
        icon: OpenExternal,
        onSelect: (event) => {
          event.preventDefault();
          event.stopPropagation();
          openExternalUrl(linkedinUrl);
        },
      });
    }
    return actions;
  };
}
