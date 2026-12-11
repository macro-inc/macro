import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { InlineTitleEditor } from '@core/component/InlineTitleEditor';
import ContactIcon from '@icon/system/regular/address-book.svg';
import { Avatar } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import { AddToPipeline } from '../add-to-pipeline';
import { RecordLastInteracted } from '../components/record-last-interacted';
import { useCrmContext } from '../context/crm-context';
import {
  type CrmContact as CrmContactResponse,
  contactArchived,
} from '../core/contact';
import {
  ContactCompanyField,
  ContactEmailField,
  ContactLinkedinField,
  ContactPhonesField,
} from './contact-properties';
import { ContactVisibilityButton } from './contact-visibility-button';
import { ContactHeadingActions } from './record-actions';
import { RecordDeleteButton } from './record-deletion';
import { RecordPrivacyControl } from './record-privacy-menu';
import { RecordVisibilityBadge } from './record-visibility-badge';
import { useCompanyQuery, useSetContactNameMutation } from './use-crm';

// Renames overwrite `crm_contacts.name`, which is already team-scoped —
// no global directory involved (unlike company renames).
function TitleEditor(props: { contact: CrmContactResponse }) {
  const renameMutation = useSetContactNameMutation();
  return (
    <InlineTitleEditor
      // Nameless contacts display their email; committing it unchanged
      // is a no-op rather than a save.
      value={props.contact.name ?? props.contact.email ?? ''}
      placeholder="Contact"
      ariaLabel="Contact name"
      class="w-full text-2xl"
      onRename={(name) =>
        renameMutation.mutate({
          contactId: props.contact.id,
          companyId: props.contact.companyId,
          name,
        })
      }
    />
  );
}

/** The profile photo of the Macro user with this address, when there is one. */
function ContactPhoto(props: { email: string }) {
  const photo = useCrmContext().createContactPhoto?.(props.email);
  return (
    <Show when={photo?.()}>{(url) => <Avatar.Image src={url()} alt="" />}</Show>
  );
}

/**
 * Contact overview header laid out like a project: the name, then the
 * contact's facts as pills beneath it, then Email, Task, Add to pipeline and
 * Archive, which wrap together and take their own line on phones.
 */
export function ContactHeader(props: {
  contact?: CrmContactResponse;
  onOpenCompany?: (companyId: string) => boolean;
}) {
  const context = useCrmContext();
  const parent = useCompanyQuery(() => props.contact?.companyId ?? '');
  usePending('crm.contact.email_status', () => parent.query.isLoading);
  const getInitialsFromName = context.contactInitials;
  // Initials until a profile photo exists for this address.
  const initials = () => {
    const contact = props.contact;
    if (!contact?.name && !contact?.email) return undefined;
    return getInitialsFromName(contact.name, contact.email ?? '');
  };

  return (
    <div class="flex flex-col gap-4">
      <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <Avatar size="lg" class="shrink-0">
          <Show when={props.contact?.email} keyed>
            {(email) => <ContactPhoto email={email} />}
          </Show>
          <Show
            when={initials()}
            fallback={
              <Avatar.Fallback>
                <ContactIcon class="size-5 text-ink-muted" />
              </Avatar.Fallback>
            }
            keyed
          >
            {(value) => (
              <Avatar.Fallback class="font-semibold">{value}</Avatar.Fallback>
            )}
          </Show>
        </Avatar>
        <h1 class="min-w-0 max-w-full mobile:flex-1 text-2xl font-semibold">
          <Show
            when={props.contact}
            fallback={
              <Skeleton.Root label="Loading contact">
                <Skeleton.Line size="title" width={192} />
              </Skeleton.Root>
            }
          >
            {(contact) => <TitleEditor contact={contact()} />}
          </Show>
        </h1>
        <Show when={props.contact}>
          {(contact) => (
            <RecordVisibilityBadge
              private={!!contact().private}
              archived={contactArchived(contact())}
            />
          )}
        </Show>
        <Show when={props.contact}>
          {(contact) => (
            <ContactVisibilityButton
              identity
              contactId={contact().id}
              onOpenCompany={props.onOpenCompany}
            />
          )}
        </Show>
      </div>
      <Show when={parent.company()?.emailSync === false}>
        <span class="self-start text-xs text-ink-muted">
          {t('crmRecord.emailBlocked')}
        </span>
      </Show>
      <Show
        when={props.contact}
        fallback={
          <Skeleton.Root label="Loading contact details" class="flex gap-2">
            <Skeleton.Box radius="full" class="h-7 w-32" />
            <Skeleton.Box radius="full" class="h-7 w-24" />
            <Skeleton.Box radius="full" class="h-7 w-28" />
          </Skeleton.Root>
        }
      >
        {(contact) => (
          <>
            <div
              class="flex flex-wrap items-center gap-2"
              aria-label="Contact details"
            >
              <ContactEmailField contact={contact()} surface="header" />
              <ContactCompanyField
                contact={contact()}
                surface="header"
                onOpenCompany={props.onOpenCompany}
              />
              <ContactLinkedinField contact={contact()} surface="header" />
              <ContactPhonesField contact={contact()} surface="header" />
              <div class="flex shrink-0 items-center gap-2 mobile:w-full">
                <ContactHeadingActions contact={contact()} />
                <AddToPipeline
                  record={{
                    type: 'contact',
                    id: contact().id,
                    name: contact().name || (contact().email ?? ''),
                    detail: contact().email ?? '',
                  }}
                />
                <RecordPrivacyControl
                  kind="contact"
                  id={contact().id}
                  private={!!contact().private}
                />
                <ContactVisibilityButton
                  contactId={contact().id}
                  onOpenCompany={props.onOpenCompany}
                />
                <RecordDeleteButton
                  record={{
                    type: 'contact',
                    id: contact().id,
                    name: contact().name || (contact().email ?? ''),
                  }}
                />
              </div>
            </div>
            <RecordLastInteracted at={contact().lastInteraction} />
          </>
        )}
      </Show>
    </div>
  );
}
