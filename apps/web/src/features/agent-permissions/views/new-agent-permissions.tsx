import { t } from '@app/lib/i18n';
import { createMemo, createSignal, Match, Switch } from 'solid-js';
import {
  type AgentChoice,
  PermissionSource,
  type SourceMode,
} from '../components/permission-source';
import { PermissionTable } from '../components/permission-table';
import { PermissionTableSkeleton } from '../components/permission-table-skeleton';
import { MACRO_IDS } from '../core/macro-ids';
import {
  type NewAgentPermissions,
  policyAgentId,
  sameAgent,
} from '../core/policy-source';
import {
  applyUpdate,
  draftEntries,
  type EntriesUpdate,
  exceptionUpdate,
  permissionTable,
  setDefaultUpdate,
} from '../core/policy-table';
import {
  useAgentPolicyQuery,
  usePermissionCatalogQuery,
} from '../queries/policy';

/** The form's starting choice: follow Macro. */
export function defaultNewAgentPermissions(): NewAgentPermissions {
  return { mode: 'follow', agentId: MACRO_IDS.persona };
}

/**
 * The new-agent form's Permissions section (designs 08 and 08b). Nothing is
 * saved here: the form keeps the choice and applies it once the agent exists
 * (`newAgentPolicyCall`). "Set my own permissions" starts from a copy of the
 * agent it was following, as switching an existing agent does.
 */
export function NewAgentPermissionsSection(props: {
  candidates: readonly AgentChoice[];
  value: NewAgentPermissions;
  disabled?: boolean;
  onChange: (value: NewAgentPermissions) => void;
}) {
  // The agent to follow again after a look at "Set my own permissions".
  const [lastFollowed, setLastFollowed] = createSignal(MACRO_IDS.persona);
  const followedId = () =>
    props.value.mode === 'follow' ? props.value.agentId : lastFollowed();
  const catalogQuery = usePermissionCatalogQuery(() => true);
  const followedPolicy = useAgentPolicyQuery(
    () => policyAgentId(followedId(), MACRO_IDS),
    () => true
  );
  const followed = () =>
    props.candidates.find((agent) =>
      sameAgent(agent.id, followedId(), MACRO_IDS)
    );
  const ownEntries = () =>
    props.value.mode === 'own' ? props.value.entries : [];
  const rows = createMemo(() => {
    const catalog = catalogQuery.isPending ? undefined : catalogQuery.data;
    return catalog ? permissionTable(catalog, ownEntries()) : undefined;
  });

  const onMode = (mode: SourceMode) => {
    if (mode === 'follow') {
      props.onChange({ mode: 'follow', agentId: lastFollowed() });
      return;
    }
    const copied = followedPolicy.isPending
      ? []
      : (followedPolicy.data?.entries ?? []);
    props.onChange({ mode: 'own', entries: draftEntries(copied) });
  };
  const onFollow = (agentId: string) => {
    setLastFollowed(agentId);
    props.onChange({ mode: 'follow', agentId });
  };
  const change = (update: EntriesUpdate) =>
    props.onChange({
      mode: 'own',
      entries: applyUpdate(ownEntries(), update, (entry) => entry),
    });

  return (
    <PermissionSource
      mode={props.value.mode}
      followed={followed()}
      candidates={props.candidates}
      disabled={props.disabled}
      onMode={onMode}
      onFollow={onFollow}
    >
      <div class="@container flex flex-col gap-3">
        <p class="text-sm text-ink-muted">
          {t('agentPermissions.ownDescription')}
        </p>
        <Switch>
          <Match when={rows()}>
            {(loadedRows) => (
              <PermissionTable
                rows={loadedRows()}
                disabled={props.disabled}
                onSetDefault={(kind, state) =>
                  change(setDefaultUpdate(kind, state))
                }
                onSetException={(target, choice) =>
                  change(exceptionUpdate(target, choice))
                }
              />
            )}
          </Match>
          <Match when={catalogQuery.isPending}>
            <PermissionTableSkeleton />
          </Match>
          <Match when={true}>
            <p class="text-sm text-ink-muted">
              {t('agentPermissions.loadFailed')}
            </p>
          </Match>
        </Switch>
      </div>
    </PermissionSource>
  );
}
