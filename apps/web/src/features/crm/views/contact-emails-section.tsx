import { t } from '@app/lib/i18n';
import EmptyStateEmailGraphic from '@design/empty-state-email.svg';
import { Tabs } from '@ui';
import { createSignal, Match, Switch } from 'solid-js';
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
import type { CrmContact as CrmContactResponse } from '../core/contact';
import { RecordItemList } from './record-item-list';
import { readableMail, useContactMail } from './record-mail';
import { useContactEmailsQuery } from './use-crm';

export function ContactEmailsSection(props: {
  contact?: CrmContactResponse;
  onFailure?: () => void;
}) {
  const email = () => props.contact?.email ?? undefined;
  // The list covers every address; a new email goes to the primary.
  const mail = useContactMail(() => props.contact);
  const [search, setSearch] = createSignal('');
  const crm = useCrmContext();
  const [view, setView] = createSignal<EmailView>('team');
  const [signalView, setSignalView] = createSignal<EmailSignalView>('all');
  const emailsQuery = readableMail(
    useContactEmailsQuery(mail.scope, view, signalView),
    mail.block
  );
  const emptyTitle = () => {
    const signal = signalView() === 'signal';
    if (view() === 'me')
      return signal
        ? t('crmRecord.noContactSignalEmailsInInbox')
        : t('crmRecord.noContactEmailsInInbox');
    return signal
      ? t('crmRecord.noContactSignalEmails')
      : t('crmRecord.noContactEmails');
  };

  return (
    <RecordSection
      title="Emails"
      search={search()}
      onSearchChange={setSearch}
      createAction={{
        label: t('crmRecord.newEmail'),
        onClick: () => crm.openEmailComposer(email()),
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
        pending={!props.contact || mail.checking()}
        onClearSearch={() => setSearch('')}
        emptyContent={
          <Switch
            fallback={
              <CrmListEmpty
                graphic={EmptyStateEmailGraphic}
                title={emptyTitle()}
                description={t('crmRecord.contactEmailsSource')}
                action={{
                  label: t('crmRecord.newEmail'),
                  onClick: () => crm.openEmailComposer(email()),
                }}
              />
            }
          >
            <Match when={mail.block() === 'archived'}>
              <CrmListEmpty
                graphic={EmptyStateEmailGraphic}
                title={t('crmRecord.contactEmailsArchived')}
              />
            </Match>
            <Match when={mail.block() === 'syncOff'}>
              <CrmListEmpty
                graphic={EmptyStateEmailGraphic}
                title={t('crmRecord.contactEmailSyncOff')}
              />
            </Match>
          </Switch>
        }
      />
    </RecordSection>
  );
}
