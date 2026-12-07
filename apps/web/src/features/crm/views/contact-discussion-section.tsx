import { EntityDiscussion } from '@core/messages/EntityDiscussion';
import { useCrmContext } from '../context/crm-context';
import { useCrmUserId as useUserId } from './use-crm';

/** Discussion on a CRM contact, on the shared message components. */
export function ContactDiscussionSection(props: {
  contactId: string;
  /** Whether the header above it shows the contact yet. */
  headerReady: boolean;
}) {
  const userId = useUserId();
  const context = useCrmContext();
  // A linked message scrolls once the header and Pipelines card above it have
  // laid out: content arriving above it later would push it out of view.
  const cardsLoading = context.createPipelineEntriesLoading(() => ({
    type: 'contact',
    id: props.contactId,
  }));
  return (
    <EntityDiscussion
      parent={{ type: 'crm_contact', id: props.contactId }}
      canWrite={!!userId()}
      link={{ type: 'contact', id: props.contactId }}
      scrollReady={props.headerReady && !cardsLoading()}
    />
  );
}
