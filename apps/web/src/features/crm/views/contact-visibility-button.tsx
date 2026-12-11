import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { createMemo, Show } from 'solid-js';
import { RecordArchivedStatus } from '../components/record-archived-status';
import { RecordVisibilityAction } from '../components/record-visibility-action';
import { useCrmContext } from '../context/crm-context';
import { contactCompanySummary } from '../core/contact';
import {
  useCompanyQuery,
  useContactQuery,
  useIsTeamAdmin,
  useSetContactHiddenMutation,
} from './use-crm';

export function ContactVisibilityButton(props: {
  contactId: string;
  /** Restore beside an archived person's name; otherwise Archive. */
  identity?: boolean;
  onOpenCompany?: (companyId: string) => boolean;
}) {
  const context = useCrmContext();
  const contactQuery = useContactQuery(() => props.contactId);
  // The contact detail carries its company's visibility; read the company
  // only from a response without it.
  const summary = () =>
    contactQuery.isSuccess
      ? contactCompanySummary(contactQuery.data)
      : undefined;
  const parent = useCompanyQuery(() =>
    contactQuery.isSuccess && !summary()
      ? (contactQuery.data?.companyId ?? '')
      : ''
  );
  const parentHidden = () => {
    const known = summary();
    return known ? known.hidden : parent.company()?.hidden;
  };
  const parentPending = () =>
    !summary() && (parent.query.isLoading || parent.query.isError);
  const hidden = () => !!contactQuery.data?.hidden || !!parentHidden();
  const companyPending = createMemo(
    () => hidden() && !!contactQuery.data?.companyId && parentPending()
  );
  const navigation = context.createNavigation();
  const openCompany = () => {
    const id = contactQuery.data?.companyId;
    if (!id || props.onOpenCompany?.(id)) return;
    navigation.openWithSplit({ type: 'company', id }, { activate: true });
  };
  const isTeamAdmin = useIsTeamAdmin();

  const action = () => (
    <Show when={contactQuery.isSuccess ? contactQuery.data : undefined}>
      {(current) => (
        <ContactVisibilityControl
          contactId={current().id}
          name={current().name ?? current().email ?? 'Contact'}
          hidden={hidden()}
          parentArchived={parentHidden()}
          parentPending={companyPending()}
          onOpenParent={openCompany}
          canManage={isTeamAdmin()}
        />
      )}
    </Show>
  );
  return (
    <Show when={contactQuery.isSuccess && hidden() === !!props.identity}>
      <Show when={props.identity} fallback={action()}>
        <RecordArchivedStatus kind="contact" parentArchived={parentHidden()}>
          {action()}
          <Show when={!summary() && parent.query.isError}>
            <Button
              variant="link"
              size="sm"
              onClick={() => parent.query.refetch()}
            >
              {t('crmRecord.retryCompanyCheck')}
            </Button>
          </Show>
        </RecordArchivedStatus>
      </Show>
    </Show>
  );
}

/**
 * Lives only while the person is in the state it changes, so a change still
 * refreshing the lists leaves when the person flips and never holds the
 * control that comes back pending.
 */
function ContactVisibilityControl(props: {
  contactId: string;
  name: string;
  hidden: boolean;
  parentArchived: boolean | undefined;
  parentPending: boolean;
  onOpenParent: () => void;
  canManage: boolean;
}) {
  const context = useCrmContext();
  const hiddenMutation = useSetContactHiddenMutation();
  return (
    <RecordVisibilityAction
      recordId={props.contactId}
      kind="contact"
      name={props.name}
      hidden={props.hidden}
      parentArchived={props.parentArchived}
      parentPending={props.parentPending}
      onOpenParent={props.onOpenParent}
      canManage={props.canManage}
      pending={hiddenMutation.isPending}
      onChange={(hidden, onSuccess, onError) => {
        // Each press reports its own outcome, even when the opposite
        // change starts before this one has finished refreshing.
        hiddenMutation.mutateAsync({ contactId: props.contactId, hidden }).then(
          () => onSuccess(),
          () => {
            onError();
            context.feedback.failure(t('crmRecord.updateContactFailed'));
          }
        );
      }}
    />
  );
}
