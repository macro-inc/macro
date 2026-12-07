import { useCrmContactByEmailQuery } from '@app/features/crm/record-adapter';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import type { UserCardAction } from '@core/component/userCardActions';
import { openExternalUrl } from '@core/util/url';
import WideContact from '@icon/system/regular/address-book.svg';
import OpenExternal from '@icon/system/regular/arrow-square-out.svg';
import PhoneIcon from '@icon/system/regular/phone.svg';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import type { Accessor } from 'solid-js';
import { contactCardDestinations } from './core/contact';

/** CRM contact, profile, and calling actions; all require current CRM access. */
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

  return () =>
    contactCardDestinations(crmContact(), crmEnabled()).map(
      (destination, index): UserCardAction => ({
        id:
          destination.kind === 'phone'
            ? `call-${index}`
            : `open-${destination.kind}`,
        label:
          destination.kind === 'phone'
            ? t('crm.callPhone', { number: destination.formatted })
            : destination.kind === 'linkedin'
              ? 'Open LinkedIn'
              : 'Open contact',
        icon:
          destination.kind === 'phone'
            ? PhoneIcon
            : destination.kind === 'linkedin'
              ? OpenExternal
              : WideContact,
        onSelect: (event) => {
          if (!crmEnabled()) return;
          if (destination.kind === 'contact')
            return openContact(event, destination.id);
          event.preventDefault();
          event.stopPropagation();
          openExternalUrl(destination.url);
        },
      })
    );
}
