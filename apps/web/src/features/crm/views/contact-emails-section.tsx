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

  return (
    <RecordSection
      title="Emails"
      search={search()}
      onSearchChange={setSearch}
      createAction={{
        label: 'New email',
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
            aria-label="Email importance"
            size="sm"
            touch="inset"
            options={[
              { value: 'signal', label: 'Signal' },
              { value: 'all', label: 'All' },
            ]}
            value={signalView()}
            onChange={setSignalView}
          />
          <Tabs
            aria-label="Email inboxes"
            size="sm"
            touch="inset"
            options={[
              { value: 'team', label: 'Team' },
              { value: 'me', label: 'Me' },
            ]}
            value={view()}
            onChange={setView}
          />
        </RecordSectionFilters>
      }
    >
      <RecordItemList
        source={emailsQuery}
        onFailure={props.onFailure}
        search={mail.block() ? undefined : search()}
        pending={!props.contact || mail.checking()}
        onClearSearch={() => setSearch('')}
        emptyContent={
          <Switch
            fallback={
              <CrmListEmpty
                graphic={EmptyStateEmailGraphic}
                title={`No ${signalView() === 'signal' ? 'signal emails' : 'emails'} with this contact ${view() === 'me' ? 'in your inbox' : 'yet'}.`}
                description="Email this contact to start a conversation."
                action={{
                  label: 'New email',
                  onClick: () => crm.openEmailComposer(email()),
                }}
              />
            }
          >
            <Match when={mail.block() === 'archived'}>
              <CrmListEmpty
                graphic={EmptyStateEmailGraphic}
                title="Emails are hidden while this person is archived."
              />
            </Match>
            <Match when={mail.block() === 'syncOff'}>
              <CrmListEmpty
                graphic={EmptyStateEmailGraphic}
                title="Email sync is disabled for this person's company."
              />
            </Match>
          </Switch>
        }
      />
    </RecordSection>
  );
}
