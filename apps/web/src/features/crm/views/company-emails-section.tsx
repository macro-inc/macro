import { t } from '@app/lib/i18n';
import EmptyStateEmailGraphic from '@design/empty-state-email.svg';
import type { CrmCompanyEntity } from '@entity';
import { Tabs } from '@ui';
import { createSignal } from 'solid-js';
import { CrmListEmpty } from '../components/list-state';
import {
  RecordSection,
  RecordSectionFilters,
} from '../components/record-section';
import { useCrmContext } from '../context/crm-context';
import type {
  CrmEmailSignal as EmailSignalView,
  CrmEmailScope as EmailView,
} from '../context/crm-sources';
import { RecordItemList } from './record-item-list';
import { readableMail, useCompanyMail } from './record-mail';
import { useCompanyEmailsQuery } from './use-crm';

export function CompanyEmailsSection(props: {
  company?: CrmCompanyEntity;
  onFailure?: () => void;
}) {
  const mail = useCompanyMail(() => props.company);
  const [search, setSearch] = createSignal('');
  const crm = useCrmContext();
  const [view, setView] = createSignal<EmailView>('team');
  const [signalView, setSignalView] = createSignal<EmailSignalView>('all');
  const emailsQuery = readableMail(
    useCompanyEmailsQuery(mail.scope, view, signalView),
    mail.block
  );

  const emptyMessage = () => {
    if (mail.block() === 'archived')
      return t('crmRecord.companyEmailsArchived');
    const signal = signalView() === 'signal';
    if (view() === 'me')
      return signal
        ? t('crmRecord.noCompanySignalEmailsInInbox')
        : t('crmRecord.noCompanyEmailsInInbox');
    if (props.company?.emailSync === false)
      return t('crmRecord.companyEmailSyncOff');
    return signal
      ? t('crmRecord.noCompanySignalEmails')
      : t('crmRecord.noCompanyEmails');
  };

  return (
    <RecordSection
      title="Emails"
      search={search()}
      onSearchChange={setSearch}
      createAction={{
        label: t('crmRecord.newEmail'),
        disabled: props.company?.emailSync === false,
        onClick: () => crm.openEmailComposer(),
      }}
      actions={
        <RecordSectionFilters
          activeCount={
            Number(signalView() !== 'all') + Number(view() !== 'team')
          }
          onClear={() => {
            setSignalView('all');
            setView('team');
          }}
        >
          <Tabs
            aria-label={t('crmRecord.emailImportance')}
            size="sm"
            touch="inset"
            options={[
              { value: 'signal', label: t('crmRecord.importanceSignal') },
              { value: 'all', label: t('crmRecord.importanceAll') },
            ]}
            value={signalView()}
            onChange={setSignalView}
          />
          <Tabs
            aria-label={t('crmRecord.emailInboxes')}
            size="sm"
            touch="inset"
            options={[
              { value: 'team', label: t('crmRecord.inboxTeam') },
              { value: 'me', label: t('crmRecord.inboxMe') },
            ]}
            value={view()}
            onChange={setView}
          />
        </RecordSectionFilters>
      }
    >
      <RecordItemList
        source={emailsQuery}
        label={t('crmRecord.emails')}
        onFailure={props.onFailure}
        search={mail.block() ? undefined : search()}
        pending={!props.company}
        onClearSearch={() => setSearch('')}
        emptyContent={
          <CrmListEmpty
            graphic={EmptyStateEmailGraphic}
            title={emptyMessage()}
            description={
              mail.block() ? undefined : t('crmRecord.companyEmailsSource')
            }
            action={
              props.company?.emailSync === false
                ? undefined
                : {
                    label: t('crmRecord.newEmail'),
                    onClick: () => crm.openEmailComposer(),
                  }
            }
          />
        }
      />
    </RecordSection>
  );
}
