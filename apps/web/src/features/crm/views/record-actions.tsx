import { t } from '@app/lib/i18n';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import type { CrmCompanyEntity } from '@entity';
import CheckSquareIcon from '@icon/system/regular/check-square.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Show } from 'solid-js';
import { useCrmContext } from '../context/crm-context';
import type { CrmTaskRecord } from '../core/record';
import { crmTaskComposerContext } from '../task-composer';
import { CrmCopyLinkButton } from './copy-link-button';
import {
  useCompanyContactsQuery,
  useCompanyQuery,
  useContactQuery,
} from './use-crm';

/** An island segment that opens a new email to these recipients. */
function EmailAction(props: {
  /** What the tooltip says the email is; the button itself reads Email. */
  label: string;
  recipients: string[];
  disabled?: boolean;
  disabledReason?: string;
}) {
  const crm = useCrmContext();
  return (
    <HeaderActionButton
      grouped
      label={t('crmRecord.email')}
      tooltip={props.disabledReason ?? props.label}
      disabled={props.disabled}
      onClick={() => crm.openEmailComposer(props.recipients)}
      icon={<EnvelopeIcon class="size-3.5 shrink-0 pointer-events-none" />}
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
      icon={<SparkleIcon class="size-3.5 shrink-0 pointer-events-none" />}
    />
  );
}

/**
 * A new task about the record, its Companies (and for a person, Contacts)
 * property filled in as the record's Tasks section does.
 */
function TaskAction(props: {
  record: () => CrmTaskRecord | undefined;
  disabled?: boolean;
}) {
  const crm = useCrmContext();
  return (
    <HeaderActionButton
      grouped
      label={t('crmRecord.task')}
      tooltip={t('crmRecord.addTask')}
      disabled={props.disabled}
      onClick={() => {
        const record = props.record();
        if (!record) return;
        crm.openTaskComposer({
          composerContext: crmTaskComposerContext(record),
        });
      }}
      icon={<CheckSquareIcon class="size-3.5 shrink-0 pointer-events-none" />}
    />
  );
}

/**
 * A company's top-bar actions: email its team, ask Macro about it, add a task,
 * and share it to a channel or a DM. People are added from the Team section.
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
      <HeaderActionGroup label={t('crmRecord.emailTeam')}>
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
      <HeaderActionGroup label={t('crmRecord.addTask')}>
        <TaskAction
          disabled={!company()}
          record={() => {
            const current = company();
            return current ? { type: 'company', id: current.id } : undefined;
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
 * A person's top-bar actions: email them, ask Macro about them, add a task,
 * and share them to a channel or a DM.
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
      <HeaderActionGroup label={t('crmRecord.email')}>
        <EmailAction
          label={t('crmRecord.email')}
          recipients={email() ? [email() as string] : []}
          disabled={!email()}
          disabledReason={noEmailReason()}
        />
      </HeaderActionGroup>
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
      <HeaderActionGroup label={t('crmRecord.addTask')}>
        <TaskAction
          disabled={!contact()}
          record={() => {
            const current = contact();
            return current
              ? {
                  type: 'contact',
                  id: current.id,
                  companyId: current.companyId ?? undefined,
                }
              : undefined;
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
