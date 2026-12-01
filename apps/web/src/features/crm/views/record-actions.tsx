import { t } from '@app/lib/i18n';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import type { CrmCompanyEntity } from '@entity';
import CheckSquareIcon from '@icon/system/regular/check-square.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { useCrmContext } from '../context/crm-context';
import { useCompanyContactsQuery } from './use-crm';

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

/** Add a person to the company, email its team, or ask AI about it. */
export function CompanyRecordActions(props: { company?: CrmCompanyEntity }) {
  const crm = useCrmContext();
  const contacts = useCompanyContactsQuery(() =>
    props.company
      ? { companyId: props.company.id, archived: false, search: '' }
      : undefined
  );
  const recipients = () => [
    ...new Set(
      contacts.contacts
        .map((contact) => contact.email?.trim() ?? '')
        .filter((email) => email.length > 0)
    ),
  ];

  return (
    <div class="ml-auto flex shrink-0 items-center gap-2">
      <HeaderActionGroup label={t('crmRecord.companyActions')}>
        <HeaderActionButton
          grouped
          size="icon-sm"
          label={t('crmRecord.addPerson')}
          tooltip={t('crmRecord.addPerson')}
          disabled={!props.company || props.company.hidden}
          onClick={() => {
            const company = props.company;
            if (!company || company.hidden) return;
            crm.openCreateContact({ companyId: company.id });
          }}
          icon={<PlusIcon class="size-3.5 shrink-0 pointer-events-none" />}
        />
        <EmailAction
          label={t('crmRecord.emailTeam')}
          recipients={recipients()}
          disabled={!props.company || recipients().length === 0}
          disabledReason={
            props.company && !contacts.isPending && recipients().length === 0
              ? t('crmRecord.noContactsToEmail')
              : undefined
          }
        />
      </HeaderActionGroup>
      <HeaderActionGroup label={t('crmRecord.agentActions')}>
        <AskAiAction
          disabled={!props.company}
          onClick={() => {
            const company = props.company;
            if (!company) return;
            crm.openRecordChat({
              type: 'company',
              id: company.id,
              name: company.name || company.domains[0]?.domain || '',
            });
          }}
        />
      </HeaderActionGroup>
    </div>
  );
}

/** Email this person, add a task, or ask AI about them. */
export function ContactRecordActions(props: {
  contact?: {
    id: string;
    email?: string | null;
    name?: string | null;
  };
}) {
  const crm = useCrmContext();
  const email = () => props.contact?.email?.trim() || undefined;
  const noEmailReason = () =>
    props.contact && !email() ? t('crmRecord.noEmailAddress') : undefined;

  return (
    <div class="ml-auto flex shrink-0 items-center gap-2">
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
          disabled={!props.contact}
          onClick={() => {
            const current = props.contact;
            if (!current) return;
            crm.openRecordChat({
              type: 'contact',
              id: current.id,
              name: current.name || current.email || '',
            });
          }}
        />
        <HeaderActionButton
          grouped
          size="icon-sm"
          label={t('crmRecord.addTask')}
          tooltip={t('crmRecord.addTask')}
          disabled={!props.contact}
          onClick={() => crm.openTaskComposer()}
          icon={
            <CheckSquareIcon class="size-3.5 shrink-0 pointer-events-none" />
          }
        />
      </HeaderActionGroup>
    </div>
  );
}
