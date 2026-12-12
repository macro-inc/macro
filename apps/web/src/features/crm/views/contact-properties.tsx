import { t } from '@app/lib/i18n';
import { thrownResultErrorHasCode } from '@core/util/result';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import { createMemo, For, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import {
  type CompanyMoveCheck,
  ContactCompanyProperty,
} from '../components/contact-company-property';
import {
  ContactEmailList,
  ContactEmailPill,
} from '../components/contact-email-property';
import {
  ContactLinkedinChip,
  ContactLinkedinList,
} from '../components/contact-linkedin-property';
import {
  ContactPhoneChip,
  ContactPhonesList,
} from '../components/contact-phones-property';
import { ContactRoleList } from '../components/contact-role-property';
import { useCrmContext } from '../context/crm-context';
import {
  CONTACT_ROLE_MAX_CHARS,
  type CrmContact,
  contactCompanyName,
  contactCompanySummary,
  contactEmails,
} from '../core/contact';
import { privacyRefusalMessage } from '../primitives/record-privacy';
import { useCompanyQuery } from './use-crm';

function editError(error: unknown): string {
  if (thrownResultErrorHasCode(error, 'CONFLICT'))
    return t('crm.contactEditConflict');
  if (
    ['FORBIDDEN', 'UNAUTHORIZED', 'NOT_FOUND'].some((code) =>
      thrownResultErrorHasCode(error, code)
    )
  )
    return t('crm.contactEditUnavailable');
  if (thrownResultErrorHasCode(error, 'BAD_REQUEST'))
    return t('crm.contactEditInvalid');
  return t('crm.contactEditFailed');
}

/** Where a contact's properties are drawn: the record header or Record details. */
type ContactPropertySurface = 'header' | 'details';

/** Key editor state by record identity so navigation cannot reuse an old draft. */
export function ContactEmailField(props: {
  contact: CrmContact;
  surface: ContactPropertySurface;
}) {
  const mutation = useCrmContext().editContactEmail();
  // The one address on the company's domain is what links the contact to it.
  const companyEmail = () => {
    const linking = props.contact.companyDomainEmails;
    return linking?.length === 1 ? linking[0] : undefined;
  };
  return (
    <Show when={props.contact.id} keyed>
      {(_id) => (
        <Dynamic
          component={
            props.surface === 'header' ? ContactEmailPill : ContactEmailList
          }
          emails={contactEmails(props.contact)}
          primary={props.contact.email}
          manageable={props.contact.emails !== undefined}
          companyEmail={companyEmail()}
          errorMessage={(error, change) =>
            change === 'add' && thrownResultErrorHasCode(error, 'CONFLICT')
              ? t('crm.contactEmailConflict')
              : editError(error)
          }
          change={async (email, change) => {
            // Without the address list only a blank contact can add, and the
            // primary route is the one every server has for that.
            const listed = props.contact.emails !== undefined;
            await mutation.mutateAsync({
              contact: props.contact,
              email,
              change: change === 'add' && !listed ? 'primary' : change,
            });
          }}
        />
      )}
    </Show>
  );
}

/**
 * The person's LinkedIn profile: a chip in the header when one is set, and
 * the editable row in Record details. Servers that predate the field omit it
 * (`undefined`), and the field then shows nowhere.
 */
export function ContactLinkedinField(props: {
  contact: CrmContact;
  surface: ContactPropertySurface;
}) {
  const mutation = useCrmContext().editContactLinkedin();
  return (
    <Show when={props.contact.id} keyed>
      {(contactId) => (
        <Show
          when={props.surface === 'details'}
          fallback={
            <Show when={props.contact.linkedinUrl}>
              {(url) => <ContactLinkedinChip url={url()} />}
            </Show>
          }
        >
          <ContactLinkedinList
            url={props.contact.linkedinUrl ?? null}
            errorMessage={(error) =>
              thrownResultErrorHasCode(error, 'BAD_REQUEST')
                ? t('crm.linkedinInvalid')
                : editError(error)
            }
            invalidValue={(error) =>
              thrownResultErrorHasCode(error, 'BAD_REQUEST')
            }
            save={async (url) => {
              await mutation.mutateAsync({ contactId, url });
            }}
          />
        </Show>
      )}
    </Show>
  );
}

/**
 * The person's role in Record details. Servers that predate the field omit it
 * (`undefined`), and the row then shows nowhere.
 */
export function ContactRoleField(props: { contact: CrmContact }) {
  const mutation = useCrmContext().editContactRole();
  return (
    <Show when={props.contact.id} keyed>
      {(contactId) => (
        <ContactRoleList
          role={props.contact.role ?? null}
          errorMessage={(error) =>
            thrownResultErrorHasCode(error, 'BAD_REQUEST')
              ? t('crm.roleInvalid', { count: CONTACT_ROLE_MAX_CHARS })
              : editError(error)
          }
          invalidValue={(error) =>
            thrownResultErrorHasCode(error, 'BAD_REQUEST')
          }
          save={async (role) => {
            await mutation.mutateAsync({ contactId, role });
          }}
        />
      )}
    </Show>
  );
}

export function ContactPhonesField(props: {
  contact: CrmContact;
  surface: ContactPropertySurface;
}) {
  const mutation = useCrmContext().editContactPhones();
  const enabled = useCrmContext().phoneNumbers;
  return (
    <Show when={props.contact.id} keyed>
      {(contactId) => (
        <Show when={enabled().enabled && props.contact.phones !== undefined}>
          <Show
            when={props.surface === 'details'}
            fallback={
              <For each={props.contact.phones}>
                {(phone) => <ContactPhoneChip phone={phone} />}
              </For>
            }
          >
            <ContactPhonesList
              phones={props.contact.phones ?? []}
              errorMessage={(error) =>
                thrownResultErrorHasCode(error, 'BAD_REQUEST')
                  ? t('crm.phoneInvalid')
                  : editError(error)
              }
              invalidValue={(error) =>
                thrownResultErrorHasCode(error, 'BAD_REQUEST')
              }
              save={async (phones) => {
                await mutation.mutateAsync({ contactId, phones });
              }}
            />
          </Show>
        </Show>
      )}
    </Show>
  );
}

export function ContactCompanyField(props: {
  contact: CrmContact;
  surface: ContactPropertySurface;
  onOpenCompany?: (id: string) => boolean;
}) {
  const context = useCrmContext();
  const mutation = context.editContactCompany();
  // The contact detail names its company; read the company only without it.
  const summary = () => contactCompanySummary(props.contact);
  const { company } = useCompanyQuery(() =>
    summary() ? '' : (props.contact.companyId ?? '')
  );
  const companyName = () => {
    const known = summary();
    return known ? contactCompanyName(known) : company()?.name;
  };
  const navigation = context.createNavigation();
  const openCompany = useSplitNavigationHandler<HTMLButtonElement>((event) => {
    const id = props.contact.companyId;
    if (!id) return;
    if (!event.shiftKey && props.onOpenCompany?.(id)) return;
    navigation.openWithSplit(
      { type: 'company', id },
      { activate: true, preferNewSplit: event.shiftKey }
    );
  });
  // Older servers omit the classification; the relation then stays read-only.
  const independent = () => props.contact.companyDomain === false;
  const privateRecords = context.privateRecordsEnabled();
  // Private only through a private company: leaving it makes the person the
  // team's again, which needs private records on. An older server's detail
  // doesn't say, so it counts as through the company.
  const sharedOnLeaving = () =>
    !!summary()?.private && props.contact.ownPrivate !== true;
  const heldByPrivateCompany = () => !privateRecords() && sharedOnLeaving();
  const editable = createMemo(
    () =>
      independent() &&
      !heldByPrivateCompany() &&
      (props.contact.personalEmail === true || !props.contact.companyId)
  );
  const removable = createMemo(() => independent() && !heldByPrivateCompany());
  const removalShares = createMemo(() => privateRecords() && sharedOnLeaving());
  // Without the destination's visibility no move can be told apart from one
  // that changes who sees the person, so an unchecked rollout asks for a retry.
  const checkMove = async (companyId: string): Promise<CompanyMoveCheck> => {
    try {
      return await checkMoveVisibility(companyId);
    } catch (error) {
      if (
        thrownResultErrorHasCode(error, 'private_records_availability_unknown')
      )
        return { kind: 'refused', message: t('crmRecord.privacyUnchecked') };
      throw error;
    }
  };
  const checkMoveVisibility = async (
    companyId: string
  ): Promise<CompanyMoveCheck> => {
    if (!privateRecords()) return { kind: 'save' };
    if (props.contact.private && !sharedOnLeaving()) return { kind: 'save' };
    const company = await context.readRecordPrivacy({
      kind: 'company',
      id: companyId,
    });
    const toPrivate = company.visibility === 'private';
    if (props.contact.private) {
      if (toPrivate) return { kind: 'save' };
      if (!company.authoring)
        return { kind: 'refused', message: t('crmRecord.privacyUnavailable') };
      return { kind: 'confirm', becomes: 'team' };
    }
    if (!toPrivate) return { kind: 'save' };
    const person = await context.readRecordPrivacy({
      kind: 'contact',
      id: props.contact.id,
    });
    if (!person.authoring)
      return { kind: 'refused', message: t('crmRecord.privacyUnavailable') };
    if (person.privateRefusal)
      return {
        kind: 'refused',
        message: privacyRefusalMessage(person.privateRefusal),
      };
    return { kind: 'confirm', becomes: 'private' };
  };
  return (
    <Show when={props.contact.id} keyed>
      {(_id) => (
        <ContactCompanyProperty
          surface={props.surface}
          editable={editable()}
          removable={removable()}
          removalShares={removalShares()}
          lockedReason={(() => {
            if (props.contact.companyDomain)
              return t('crm.contactCompanyLinkedByEmail');
            if (heldByPrivateCompany()) return t('crmRecord.privacyInherited');
            return undefined;
          })()}
          excludeCompany={
            !privateRecords() && !props.contact.private
              ? (company) => !!company.private
              : undefined
          }
          markPrivate={privateRecords()}
          checkMove={checkMove}
          companyId={props.contact.companyId}
          companyName={companyName()}
          errorMessage={editError}
          save={async (companyId) => {
            await mutation.mutateAsync({ contact: props.contact, companyId });
          }}
          openCompany={openCompany}
        />
      )}
    </Show>
  );
}
