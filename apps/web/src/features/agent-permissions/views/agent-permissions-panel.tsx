import { formatLocale, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui';
import {
  createMemo,
  createSignal,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import {
  type AgentChoice,
  PermissionSource,
  type SourceMode,
} from '../components/permission-source';
import { PermissionTable } from '../components/permission-table';
import { PermissionTableSkeleton } from '../components/permission-table-skeleton';
import { saveErrorMessage } from '../components/settings-wording';
import { MACRO_IDS } from '../core/macro-ids';
import type {
  PermissionKind,
  PermissionState,
  PermissionTarget,
} from '../core/model';
import { policyAgentId, policySource, sameAgent } from '../core/policy-source';
import {
  type EntriesUpdate,
  type ExceptionChoice,
  exceptionUpdate,
  permissionTable,
  setDefaultUpdate,
} from '../core/policy-table';
import {
  useAgentPolicyQuery,
  useChoosePolicyMutation,
  useEditPolicyEntriesMutation,
  usePermissionCatalogQuery,
} from '../queries/policy';

/**
 * One agent's permissions, expanded inline under its row in Settings →
 * Agents (designs 01b and 10). Macro's own permissions are the table alone;
 * any other agent also chooses where they come from (design 08's two tabs):
 * following another agent by reference, or a policy of its own.
 */
export function AgentPermissionsPanel(props: {
  agent: AgentChoice;
  /** Agents this one may follow (the person's others and Macro). */
  candidates: readonly AgentChoice[];
}) {
  const agentId = () => policyAgentId(props.agent.id, MACRO_IDS);
  const catalogQuery = usePermissionCatalogQuery(() => true);
  const policyQuery = useAgentPolicyQuery(agentId, () => true);
  const edit = useEditPolicyEntriesMutation();
  const choose = useChoosePolicyMutation();
  // "Use another agent's permissions" picked while on an own policy: the
  // tab shows until an agent is chosen; nothing changes before that.
  const [pickingAgent, setPickingAgent] = createSignal(false);

  const catalog = () =>
    catalogQuery.isPending ? undefined : catalogQuery.data;
  const policy = () => (policyQuery.isPending ? undefined : policyQuery.data);
  const rows = createMemo(() => {
    const loadedCatalog = catalog();
    const loadedPolicy = policy();
    if (!loadedCatalog || !loadedPolicy) return undefined;
    return permissionTable(loadedCatalog, loadedPolicy.entries);
  });
  const source = () => {
    const loaded = policy();
    return loaded ? policySource(loaded) : undefined;
  };
  const mode = (): SourceMode =>
    pickingAgent() || source()?.mode === 'follow' ? 'follow' : 'own';
  const followed = () => {
    const current = source();
    if (pickingAgent() || current?.mode !== 'follow') return undefined;
    return props.candidates.find((agent) =>
      sameAgent(agent.id, current.agentId, MACRO_IDS)
    );
  };
  const sharedNames = () => {
    const current = source();
    if (current?.mode !== 'own' || current.sharedWith.length === 0) return;
    const names = current.sharedWith.flatMap((id) => {
      const agent = props.candidates.find((candidate) =>
        sameAgent(candidate.id, id, MACRO_IDS)
      );
      return agent ? [`@${agent.tag}`] : [];
    });
    if (names.length === 0) return;
    return {
      count: names.length,
      agents: new Intl.ListFormat(formatLocale(), {
        type: 'conjunction',
      }).format(names),
    };
  };

  const save = (update: EntriesUpdate) => {
    const loaded = policy();
    if (!loaded) return;
    edit.mutate(
      { agentId: agentId(), policyId: loaded.policyId, update },
      { onError: (error) => toast.failure(saveErrorMessage(error)) }
    );
  };
  const onSetDefault = (kind: PermissionKind, state: PermissionState) =>
    save(setDefaultUpdate(kind, state));
  const onSetException = (target: PermissionTarget, choice: ExceptionChoice) =>
    save(exceptionUpdate(target, choice));

  const chooseSource = (choice: { followAgentId: string } | { own: true }) =>
    choose.mutate(
      { agentId: agentId(), choice },
      {
        onSuccess: () => setPickingAgent(false),
        onError: () => toast.failure(t('agentPermissions.chooseFailed')),
      }
    );
  const onMode = (next: SourceMode) => {
    if (next === 'follow') {
      setPickingAgent(true);
      return;
    }
    if (pickingAgent()) {
      setPickingAgent(false);
      return;
    }
    chooseSource({ own: true });
  };

  const table = (): JSX.Element => (
    <Show when={rows()}>
      {(loadedRows) => (
        <PermissionTable
          rows={loadedRows()}
          disabled={choose.isPending}
          onSetDefault={onSetDefault}
          onSetException={onSetException}
        />
      )}
    </Show>
  );

  return (
    <div class="@container flex flex-col gap-3">
      <Switch>
        <Match when={catalogQuery.isPending || policyQuery.isPending}>
          <PermissionTableSkeleton />
        </Match>
        <Match when={!rows()}>
          <div class="flex flex-wrap items-center gap-3 py-2 text-sm text-ink-muted">
            {t('agentPermissions.loadFailed')}
            <Button
              variant="ghost"
              size="sm"
              onClick={() => {
                if (catalogQuery.isError) {
                  fireAndForget(catalogQuery.refetch(), 'agent-permissions');
                }
                if (policyQuery.isError) {
                  fireAndForget(policyQuery.refetch(), 'agent-permissions');
                }
              }}
            >
              {t('agentPermissions.retry')}
            </Button>
          </div>
        </Match>
        <Match when={props.agent.macro}>{table()}</Match>
        <Match when={true}>
          <PermissionSource
            mode={mode()}
            followed={followed()}
            candidates={props.candidates.filter(
              (agent) => !sameAgent(agent.id, props.agent.id, MACRO_IDS)
            )}
            disabled={choose.isPending}
            onMode={onMode}
            onFollow={(id) =>
              chooseSource({ followAgentId: policyAgentId(id, MACRO_IDS) })
            }
          >
            {table()}
          </PermissionSource>
        </Match>
      </Switch>
      <Show when={mode() === 'own' && sharedNames()}>
        {(shared) => (
          <p class="text-xs text-ink-muted">
            {t('agentPermissions.sharedWith', shared())}
          </p>
        )}
      </Show>
    </div>
  );
}
