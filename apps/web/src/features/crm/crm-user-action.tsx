import { useCrmContactByEmailQuery } from '@app/features/crm/record-adapter';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import type { UserCardAction } from '@core/component/userCardActions';
import { enableCrmPhoneNumbers } from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import { openExternalUrl } from '@core/util/url';
import WideContact from '@icon/system/regular/address-book.svg';
import OpenExternal from '@icon/system/regular/arrow-square-out.svg';
import PhoneIcon from '@icon/system/regular/phone.svg';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { match } from 'ts-pattern';
import { contactCardDestinations } from './core/contact';

type PhoneDisplayFormatter = (phone: string, fallback?: string) => string;

let cachedPhoneFormatter: PhoneDisplayFormatter | undefined;
let pendingPhoneFormatter: Promise<PhoneDisplayFormatter> | undefined;

async function importPhoneDisplayFormatter(): Promise<PhoneDisplayFormatter> {
  try {
    const mod = await import('./core/phone');
    cachedPhoneFormatter = mod.formatPhoneForDisplay;
    return mod.formatPhoneForDisplay;
  } finally {
    pendingPhoneFormatter = undefined;
  }
}

/**
 * Loads the phone formatter lazily so `libphonenumber-js/min` stays out of
 * startup chunks that mount person-card triggers.
 */
function loadPhoneDisplayFormatter(): Promise<PhoneDisplayFormatter> {
  if (cachedPhoneFormatter) return Promise.resolve(cachedPhoneFormatter);
  pendingPhoneFormatter ??= importPhoneDisplayFormatter();
  return pendingPhoneFormatter;
}

/** CRM contact, profile, and calling actions; all require current CRM access. */
export function createCrmUserCardActions(
  email: Accessor<string | undefined>,
  phoneNumbers: Accessor<{ enabled: boolean }> = useFeatureFlag(
    enableCrmPhoneNumbers
  )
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

  const [formatPhone, setFormatPhone] = createSignal<
    PhoneDisplayFormatter | undefined
  >(cachedPhoneFormatter);
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  const loadFormatter = async () => {
    const formatter = await loadPhoneDisplayFormatter();
    if (!disposed) setFormatPhone(() => formatter);
  };

  const needsPhoneFormatter = () =>
    !formatPhone() &&
    phoneNumbers().enabled &&
    (crmContact()?.phones?.length ?? 0) > 0;

  createEffect(
    on(needsPhoneFormatter, (needed) => {
      if (needed) fireAndForget(loadFormatter(), 'crm');
    })
  );

  const openContact = (event: MouseEvent, contactId: string) => {
    event.preventDefault();
    event.stopPropagation();
    openWithSplit(
      { type: 'contact', id: contactId },
      { preferNewSplit: event.shiftKey, reopen: 'latest' }
    );
  };

  return () =>
    contactCardDestinations(crmContact(), crmEnabled())
      .filter(
        (destination) => destination.kind !== 'phone' || phoneNumbers().enabled
      )
      .map(
        (destination, index): UserCardAction => ({
          id:
            destination.kind === 'phone'
              ? `call-${index}`
              : `open-${destination.kind}`,
          ...match(destination)
            .with({ kind: 'phone' }, (phone) => {
              const format = formatPhone();
              return {
                label: t('crm.callPhone', {
                  number: format
                    ? format(phone.phone, phone.formatted)
                    : phone.formatted,
                }),
                icon: PhoneIcon,
              };
            })
            .with({ kind: 'linkedin' }, () => ({
              label: 'Open LinkedIn',
              icon: OpenExternal,
            }))
            .with({ kind: 'contact' }, () => ({
              label: 'Open contact',
              icon: WideContact,
            }))
            .exhaustive(),
          onSelect: (event) => {
            if (!crmEnabled()) return;
            if (destination.kind === 'phone' && !phoneNumbers().enabled) return;
            if (destination.kind === 'contact')
              return openContact(event, destination.id);
            event.preventDefault();
            event.stopPropagation();
            openExternalUrl(destination.url);
          },
        })
      );
}
