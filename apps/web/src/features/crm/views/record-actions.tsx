import { t } from '@app/lib/i18n';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import type { CrmCompanyEntity } from '@entity';
import CheckSquareIcon from '@icon/system/regular/check-square.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { createMemo, Show } from 'solid-js';
import { RecordHeadingButton } from '../components/record-heading-button';
import { useCrmContext } from '../context/crm-context';
import { type CrmContact, teamEmailRecipients } from '../core/contact';
import type { CrmTaskRecord } from '../core/record';
import { crmTaskComposerContext } from '../task-composer';
import { CrmCopyLinkButton } from './copy-link-button';
import {
  useCompanyContactsQuery,
  useCompanyQuery,
  useContactQuery,
} from './use-crm';

/** Opens a new email to these recipients. */
function EmailAction(props: {
  /** What the tooltip says the email is; the button itself reads Email. */
  label: string;
  recipients: string[];
  disabledReason?: string;
}) {
  const crm = useCrmContext();
  return (
    <RecordHeadingButton
      label={t('crmRecord.email')}
      tooltip={props.disabledReason ?? props.label}
      disabled={props.recipients.length === 0}
      onClick={() => crm.openEmailComposer(props.recipients)}
      icon={<EnvelopeIcon class="size-3 mobile:size-4" />}
    />
  );
}

/**
 * A new task about the record, its Companies (and for a person, Contacts)
 * property filled in as the record's Tasks section does.
 */
function TaskAction(props: { record: CrmTaskRecord }) {
  const crm = useCrmContext();
  return (
    <RecordHeadingButton
      label={t('crmRecord.task')}
      tooltip={t('crmRecord.addTask')}
      onClick={() =>
        crm.openTaskComposer({
          composerContext: crmTaskComposerContext(props.record),
        })
      }
      icon={<CheckSquareIcon class="size-3 mobile:size-4" />}
    />
  );
}

/** Ask Macro, labelled as a document's header has it. */
function AskMacroAction(props: { onClick: () => void; disabled?: boolean }) {
  return (
    <HeaderActionButton
      grouped
      label={t('entityActions.askMacro')}
      tooltip={t('entityActions.askMacro')}
      disabled={props.disabled}
      onClick={props.onClick}
      icon={
        <SparkleIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
      }
    />
  );
}

/**
 * Beside a company's name: email its team (the people on its first Team page
 * with an address) and add a task about it.
 */
export function CompanyHeadingActions(props: { company: CrmCompanyEntity }) {
  const contacts = useCompanyContactsQuery(() => ({
    companyId: props.company.id,
    archived: false,
    search: '',
  }));
  const recipients = () => teamEmailRecipients(contacts.contacts);
  return (
    <>
      <EmailAction
        label={t('crmRecord.emailTeam')}
        recipients={recipients()}
        disabledReason={
          !contacts.isPending && recipients().length === 0
            ? t('crmRecord.noContactsToEmail')
            : undefined
        }
      />
      <TaskAction record={{ type: 'company', id: props.company.id }} />
    </>
  );
}

/** Beside a person's name: email them and add a task about them. */
export function ContactHeadingActions(props: { contact: CrmContact }) {
  const email = () => props.contact.email?.trim() || undefined;
  const recipients = createMemo(() => {
    const address = email();
    return address ? [address] : [];
  });
  return (
    <>
      <EmailAction
        label={t('crmRecord.email')}
        recipients={recipients()}
        disabledReason={email() ? undefined : t('crmRecord.noEmailAddress')}
      />
      <TaskAction
        record={{
          type: 'contact',
          id: props.contact.id,
          companyId: props.contact.companyId ?? undefined,
        }}
      />
    </>
  );
}

/**
 * A company's top-bar actions: ask Macro about it, and share it to a channel
 * or a DM. Email and Task sit beside its name; people are added from Team.
 */
export function CompanyRecordActions(props: { companyId: string }) {
  const crm = useCrmContext();
  const { company: read } = useCompanyQuery(() => props.companyId);
  const company = (): CrmCompanyEntity | undefined => read();
  const name = () => {
    const current = company();
    return current?.name || current?.domains[0]?.domain || '';
  };

  return (
    <>
      <HeaderActionGroup label={t('entityActions.askMacro')}>
        <AskMacroAction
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
 * A person's top-bar actions: ask Macro about them, and share them to a
 * channel or a DM. Email and Task sit beside their name.
 */
export function ContactRecordActions(props: { contactId: string }) {
  const crm = useCrmContext();
  const query = useContactQuery(() => props.contactId);
  const contact = () => query.data;
  const name = () => contact()?.name || contact()?.email || '';

  return (
    <>
      <HeaderActionGroup label={t('entityActions.askMacro')}>
        <AskMacroAction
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
