import { t } from '@app/lib/i18n';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import type { CrmCompanyEntity } from '@entity';
import CheckSquareIcon from '@icon/system/regular/check-square.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Show } from 'solid-js';
import { useCrmContext } from '../context/crm-context';
import { CrmCopyLinkButton } from './copy-link-button';
import {
  useCompanyContactsQuery,
  useCompanyQuery,
  useContactQuery,
} from './use-crm';

/** An island segment that opens a new email to these recipients. */
function EmailAction(props: {
  label: string;
  recipients: string[];
  disabled?: boolean;
  disabledReason?: string;
}) {
  const crm = useCrmContext();
  return (
    <HeaderActionButton
      grouped
      size="icon-sm"
      label={props.label}
      tooltip={props.disabledReason ?? props.label}
      disabled={props.disabled}
      onClick={() => crm.openEmailComposer(props.recipients)}
      icon={<EnvelopeIcon class="size-3.5 shrink-0 pointer-events-none" />}
    />
  );
}

function AskAiAction(props: { onClick: () => void; disabled?: boolean }) {
  return (
    <HeaderActionButton
      grouped
      size="icon-sm"
      label={t('crmRecord.askAi')}
      tooltip={t('crmRecord.askAi')}
      disabled={props.disabled}
      onClick={props.onClick}
      icon={<SparkleIcon class="size-3.5 shrink-0 pointer-events-none" />}
    />
  );
}

/**
 * A company's top-bar actions: add a person, email its team, ask AI about it,
 * and share it to a channel or a DM.
 */
export function CompanyRecordActions(props: { companyId: string }) {
  const crm = useCrmContext();
  const { company: read } = useCompanyQuery(() => props.companyId);
  const company = (): CrmCompanyEntity | undefined => read();
  const contacts = useCompanyContactsQuery(() => {
    const current = company();
    return current
      ? { companyId: current.id, archived: false, search: '' }
      : undefined;
  });
  const recipients = () => [
    ...new Set(
      contacts.contacts
        .map((contact) => contact.email?.trim() ?? '')
        .filter((email) => email.length > 0)
    ),
  ];
  const name = () => {
    const current = company();
    return current?.name || current?.domains[0]?.domain || '';
  };

  return (
    <>
      <HeaderActionGroup label={t('crmRecord.companyActions')}>
        <HeaderActionButton
          grouped
          size="icon-sm"
          label={t('crmRecord.addPerson')}
          tooltip={t('crmRecord.addPerson')}
          disabled={!company() || company()?.hidden}
          onClick={() => {
            const current = company();
            if (!current || current.hidden) return;
            crm.openCreateContact({ companyId: current.id });
          }}
          icon={<PlusIcon class="size-3.5 shrink-0 pointer-events-none" />}
        />
        <EmailAction
          label={t('crmRecord.emailTeam')}
          recipients={recipients()}
          disabled={!company() || recipients().length === 0}
          disabledReason={
            company() && !contacts.isPending && recipients().length === 0
              ? t('crmRecord.noContactsToEmail')
              : undefined
          }
        />
      </HeaderActionGroup>
      <HeaderActionGroup label={t('crmRecord.agentActions')}>
        <AskAiAction
          disabled={!company()}
          onClick={() => {
            const current = company();
            if (!current) return;
            crm.openRecordChat({
              type: 'company',
              id: current.id,
              name: name(),
            });
          }}
        />
      </HeaderActionGroup>
      <Show when={company()}>
        {(current) => (
          <HeaderActionGroup label={t('crmRecord.sharing')}>
            <crm.ShareRecord
              record={{ type: 'company', id: current().id, name: name() }}
            />
            <CrmCopyLinkButton grouped type="company" id={current().id} />
          </HeaderActionGroup>
        )}
      </Show>
    </>
  );
}

/**
 * A person's top-bar actions: email them, ask AI about them, add a task, and
 * share them to a channel or a DM.
 */
export function ContactRecordActions(props: { contactId: string }) {
  const crm = useCrmContext();
  const query = useContactQuery(() => props.contactId);
  const contact = () => (query.isSuccess ? query.data : undefined);
  const email = () => contact()?.email?.trim() || undefined;
  const name = () => contact()?.name || contact()?.email || '';
  const noEmailReason = () =>
    contact() && !email() ? t('crmRecord.noEmailAddress') : undefined;

  return (
    <>
      <HeaderActionGroup label={t('crmRecord.contactActions')}>
        <EmailAction
          label={t('crmRecord.email')}
          recipients={email() ? [email() as string] : []}
          disabled={!email()}
          disabledReason={noEmailReason()}
        />
      </HeaderActionGroup>
      <HeaderActionGroup label={t('crmRecord.agentActions')}>
        <AskAiAction
          disabled={!contact()}
          onClick={() => {
            const current = contact();
            if (!current) return;
            crm.openRecordChat({
              type: 'contact',
              id: current.id,
              name: name(),
            });
          }}
        />
        <HeaderActionButton
          grouped
          size="icon-sm"
          label={t('crmRecord.addTask')}
          tooltip={t('crmRecord.addTask')}
          disabled={!contact()}
          onClick={() => crm.openTaskComposer()}
          icon={
            <CheckSquareIcon class="size-3.5 shrink-0 pointer-events-none" />
          }
        />
      </HeaderActionGroup>
      <Show when={contact()}>
        {(current) => (
          <HeaderActionGroup label={t('crmRecord.sharing')}>
            <crm.ShareRecord
              record={{ type: 'contact', id: current().id, name: name() }}
            />
            <CrmCopyLinkButton grouped type="contact" id={current().id} />
          </HeaderActionGroup>
        )}
      </Show>
    </>
  );
}
