import { MobileDiscussion } from '@app/components/discussion/mobile-discussion';
import { EntityDiscussion } from '@core/messages/EntityDiscussion';
import { isMobile } from '@core/mobile/isMobile';
import { Show } from 'solid-js';
import { useCrmContext } from './context/crm-context';
import { useCrmUserId as useUserId } from './views/use-crm';

/** Discussion on a CRM company, on the shared message components. */
export function CompanyDiscussionSection(props: {
  companyId: string;
  /** Whether the header above it shows the company yet. */
  headerReady: boolean;
}) {
  const userId = useUserId();
  const context = useCrmContext();
  // A linked message scrolls once the header and Pipelines card above it have
  // laid out: content arriving above it later would push it out of view.
  const cardsLoading = context.createPipelineEntriesLoading(() => ({
    type: 'company',
    id: props.companyId,
  }));
  return (
    <Show when={props.companyId} keyed>
      {(companyId) => (
        <EntityDiscussion
          parent={{ type: 'crm_company', id: companyId }}
          canWrite={!!userId()}
          link={{ type: 'company', id: companyId }}
          scrollReady={props.headerReady && !cardsLoading()}
          children={
            isMobile()
              ? (conversation) => (
                  <MobileDiscussion
                    conversation={conversation}
                    parent={{ type: 'crm_company', id: companyId }}
                    canWrite={!!userId()}
                  />
                )
              : undefined
          }
        />
      )}
    </Show>
  );
}
