import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import type { CrmCompanyEntity } from '@entity';
import ChatIcon from '@icon/system/regular/chat-circle.svg';
import CheckSquareIcon from '@icon/system/regular/check-square.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Button, Dropdown } from '@ui';
import { For, Show } from 'solid-js';
import { type CrmEmailAccount, useCrmContext } from '../context/crm-context';
import { type CrmContactCompany, contactCompanySummary } from '../core/contact';
import { useCompanyContactsQuery } from './use-crm';

function AccountMenu(props: {
  accounts: CrmEmailAccount[];
  onPick: (inboxId: string) => void;
}) {
  const personal = () => props.accounts.filter((account) => account.personal);
  const shared = () => props.accounts.filter((account) => !account.personal);
  const group = (label: string, accounts: CrmEmailAccount[]) => (
    <Show when={accounts.length > 0}>
      <Dropdown.Group>
        <Dropdown.GroupLabel>{label}</Dropdown.GroupLabel>
        <For each={accounts}>
          {(account) => (
            <Dropdown.Item onSelect={() => props.onPick(account.id)}>
              {account.address}
            </Dropdown.Item>
          )}
        </For>
      </Dropdown.Group>
    </Show>
  );
  return (
    <>
      {group(t('crmRecord.personal'), personal())}
      {group(t('crmRecord.company'), shared())}
    </>
  );
}

function EmailButton(props: {
  label: string;
  recipients: string[];
  primary?: boolean;
  disabled?: boolean;
  disabledReason?: string;
}) {
  const crm = useCrmContext();
  const accounts = crm.emailAccounts();
  const send = (inboxId?: string) =>
    crm.openEmailComposer(props.recipients, inboxId);
  return (
    <Show
      when={accounts().length > 1 && !props.disabled}
      fallback={
        <Button
          variant={props.primary ? 'primary' : 'secondary'}
          size="xs"
          finish="flat"
          class="gap-1"
          disabled={props.disabled}
          tooltip={props.disabled ? props.disabledReason : undefined}
          onClick={() => send(accounts()[0]?.id)}
        >
          <EnvelopeIcon class="size-3" />
          {props.label}
        </Button>
      }
    >
      <Dropdown>
        <Dropdown.Trigger
          variant={props.primary ? 'primary' : 'secondary'}
          size="xs"
          finish="flat"
          class="gap-1"
        >
          <EnvelopeIcon class="size-3" />
          {props.label}
        </Dropdown.Trigger>
        <Dropdown.Content>
          <AccountMenu accounts={accounts()} onPick={send} />
        </Dropdown.Content>
      </Dropdown>
    </Show>
  );
}

/** Add a person to the company, or email its team. */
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
    <div class="ml-auto flex flex-wrap items-center justify-end gap-2">
      <Button
        variant="primary"
        size="xs"
        finish="flat"
        class="gap-1"
        disabled={!props.company || props.company.hidden}
        onClick={() => {
          const company = props.company;
          if (!company || company.hidden) return;
          crm.openCreateContact({ companyId: company.id });
        }}
      >
        <PlusIcon class="size-3" />
        {t('crmRecord.addPerson')}
      </Button>
      <EmailButton
        label={t('crmRecord.emailTeam')}
        recipients={recipients()}
        disabled={!props.company || recipients().length === 0}
        disabledReason={
          props.company && !contacts.isPending && recipients().length === 0
            ? t('crmRecord.noContactsToEmail')
            : undefined
        }
      />
    </div>
  );
}

/** Message, task, email, or ask about this person or their company. */
export function ContactRecordActions(props: {
  contact?: {
    id: string;
    companyId?: string | null;
    email?: string | null;
    name?: string | null;
    company?: CrmContactCompany | null;
  };
}) {
  const crm = useCrmContext();
  const contact = () => props.contact;
  const email = () => props.contact?.email?.trim() || undefined;
  const noEmailReason = () =>
    props.contact && !email() ? t('crmRecord.noEmailAddress') : undefined;
  const ask = (record: {
    type: 'company' | 'contact';
    id: string;
    name: string;
  }) => crm.openRecordChat(record);

  return (
    <div class="ml-auto flex flex-wrap items-center justify-end gap-2">
      <EmailButton
        label={t('crmRecord.email')}
        recipients={email() ? [email() as string] : []}
        primary
        disabled={!email()}
        disabledReason={noEmailReason()}
      />
      <Button
        variant="secondary"
        size="xs"
        finish="flat"
        class="gap-1"
        disabled={!email()}
        tooltip={noEmailReason()}
        onClick={() => {
          const email = contact()?.email;
          if (email) fireAndForget(crm.openDirectMessage(email), 'crm');
        }}
      >
        <ChatIcon class="size-3" />
        {t('crmRecord.message')}
      </Button>
      <Button
        variant="secondary"
        size="xs"
        finish="flat"
        class="gap-1"
        disabled={!contact()}
        onClick={() => crm.openTaskComposer()}
      >
        <CheckSquareIcon class="size-3" />
        {t('crmRecord.addTask')}
      </Button>
      <Dropdown>
        <Dropdown.Trigger
          size="xs"
          finish="flat"
          class="gap-1"
          disabled={!contact()}
        >
          <SparkleIcon class="size-3" />
          {t('crmRecord.askAi')}
        </Dropdown.Trigger>
        <Dropdown.Content>
          <Dropdown.Group>
            <Dropdown.Item
              onSelect={() => {
                const current = contact();
                if (!current) return;
                ask({
                  type: 'contact',
                  id: current.id,
                  name: current.name || current.email || '',
                });
              }}
            >
              {t('crmRecord.askAboutPerson')}
            </Dropdown.Item>
            <Dropdown.Item
              disabled={!contact()?.companyId}
              disabledReason={
                contact() && !contact()?.companyId
                  ? t('crmRecord.noCompany')
                  : undefined
              }
              onSelect={() => {
                const current = contact();
                const companyId = current?.companyId;
                if (!current || !companyId) return;
                const company = contactCompanySummary(current);
                ask({
                  type: 'company',
                  id: companyId,
                  name: company?.name || company?.domain || '',
                });
              }}
            >
              {t('crmRecord.askAboutCompany')}
            </Dropdown.Item>
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
    </div>
  );
}
