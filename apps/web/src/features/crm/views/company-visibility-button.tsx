import { t } from '@app/lib/i18n';
import { Show } from 'solid-js';
import { RecordArchivedStatus } from '../components/record-archived-status';
import { RecordVisibilityAction } from '../components/record-visibility-action';
import { useCrmContext } from '../context/crm-context';
import {
  useCompanyQuery,
  useIsTeamAdmin,
  useSetCompanyHiddenMutation,
} from './use-crm';

export function CompanyVisibilityButton(props: {
  companyId: string;
  /** Restore beside an archived company's name; otherwise Archive. */
  identity?: boolean;
}) {
  const { company } = useCompanyQuery(() => props.companyId);
  return (
    <Show when={company() && company()?.hidden === !!props.identity}>
      <Show
        when={props.identity}
        fallback={<CompanyVisibilityControl companyId={props.companyId} />}
      >
        <RecordArchivedStatus kind="company">
          <CompanyVisibilityControl companyId={props.companyId} />
        </RecordArchivedStatus>
      </Show>
    </Show>
  );
}

/**
 * Lives only while the company is in the state it changes, so a change still
 * refreshing the lists leaves when the company flips and never holds the
 * control that comes back pending.
 */
function CompanyVisibilityControl(props: { companyId: string }) {
  const context = useCrmContext();
  const { company } = useCompanyQuery(() => props.companyId);
  const isAdmin = useIsTeamAdmin();
  const mutation = useSetCompanyHiddenMutation();
  return (
    <Show when={company()}>
      {(current) => (
        <RecordVisibilityAction
          recordId={current().id}
          kind="company"
          name={current().name}
          hidden={current().hidden}
          canManage={isAdmin()}
          pending={mutation.isPending}
          onChange={(hidden, success, failure) => {
            // Each press reports its own outcome, even when the opposite
            // change starts before this one has finished refreshing.
            mutation.mutateAsync({ companyId: current().id, hidden }).then(
              () => success(),
              () => {
                failure();
                context.feedback.failure(t('crmRecord.updateCompanyFailed'));
              }
            );
          }}
        />
      )}
    </Show>
  );
}
