import { createSignal, Show } from 'solid-js';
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
  grouped?: boolean;
  labelled?: boolean;
  identity?: boolean;
}) {
  const context = useCrmContext();
  const { company } = useCompanyQuery(() => props.companyId);
  const isAdmin = useIsTeamAdmin();
  const mutation = useSetCompanyHiddenMutation();
  const [requested, setRequested] = createSignal<boolean>();
  const action = () => (
    <Show when={company()}>
      {(current) => (
        <RecordVisibilityAction
          recordId={current().id}
          kind="company"
          name={current().name}
          hidden={current().hidden}
          grouped={props.grouped}
          labelled={props.labelled}
          canManage={isAdmin()}
          // Once the change lands only the lists are refreshing, and the
          // control already offers the opposite change.
          pending={mutation.isPending && requested() !== current().hidden}
          onChange={(hidden, success, failure) => {
            setRequested(hidden);
            // Each press reports its own outcome, even when the opposite
            // change starts before this one has finished refreshing.
            mutation.mutateAsync({ companyId: current().id, hidden }).then(
              () => {
                success();
                context.feedback.success(
                  hidden ? 'Company archived' : 'Company restored'
                );
              },
              () => {
                failure();
                context.feedback.failure('Could not update company');
              }
            );
          }}
        />
      )}
    </Show>
  );
  return (
    <Show when={company() && (!props.identity || company()?.hidden)}>
      <Show when={props.identity} fallback={action()}>
        <RecordArchivedStatus kind="company">{action()}</RecordArchivedStatus>
      </Show>
    </Show>
  );
}
