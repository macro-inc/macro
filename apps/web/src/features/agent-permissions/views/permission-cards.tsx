/**
 * The agent-permissions cards as a session shows them: each card with its
 * "Edit permissions" link (only while the flag is on, since the settings page
 * is flagged too), and the ChangePermissions proposal wired to the person's
 * policy API.
 */

import { t } from '@app/lib/i18n';
import { createSignal } from 'solid-js';
import { BlockedByPermissionsCard } from '../components/blocked-by-permissions-card';
import {
  PermissionProposalCard,
  type ProposalStatus,
} from '../components/permission-proposal-card';
import { ShowPermissionsCard } from '../components/show-permissions-card';
import { kindList, stateName, targetLabel } from '../components/wording';
import type {
  ChangePermissionsResult,
  PermissionState,
  ResolvedMethod,
  ShowPermissionsResult,
} from '../core/model';
import { alreadyAllowedKinds, isProposalApplied } from '../core/permissions';
import {
  useAgentPolicyQuery,
  useApplyPolicyEntriesMutation,
  usePermissionCatalogQuery,
} from '../queries/policy';
import { useAgentPermissionsFlag } from '../use-agent-permissions-flag';
import {
  currentAppPath,
  useOpenAgentPermissions,
} from './open-agent-permissions';

/** Opens the agent's settings, or nothing while the flag is off. */
function useEditPermissions(agentId: () => string | undefined) {
  const flag = useAgentPermissionsFlag();
  const open = useOpenAgentPermissions();
  return () => {
    const id = agentId();
    if (!flag() || !id) return undefined;
    return () => open(id, { returnTo: currentAppPath() });
  };
}

export function BlockedPermissionsNotice(props: {
  agentId?: string;
  agent: string;
  methods: readonly ResolvedMethod[];
}) {
  const edit = useEditPermissions(() => props.agentId);
  return (
    <BlockedByPermissionsCard
      agent={props.agent}
      methods={props.methods}
      onEditPermissions={edit()}
    />
  );
}

export function ShowPermissionsNotice(props: {
  agent: string;
  result: ShowPermissionsResult;
}) {
  const edit = useEditPermissions(() => props.result.agentId);
  return (
    <ShowPermissionsCard
      agent={props.agent}
      rows={props.result.rows}
      reason={props.result.reason}
      onEditPermissions={edit()}
    />
  );
}

/**
 * A ChangePermissions proposal. Apply writes the Proposed column (as edited)
 * to the agent's policy; the card then reads the live policy, so one already
 * applied elsewhere shows Applied. Deny only closes it here: the agent was
 * already told nothing changed until a person applies it.
 */
export function PermissionProposal(props: {
  agent: string;
  owner: string;
  /** The viewer owns the policy. */
  canAnswer: boolean;
  result: ChangePermissionsResult;
}) {
  const flag = useAgentPermissionsFlag();
  const edit = useEditPermissions(() => props.result.agentId);
  const policyQuery = useAgentPolicyQuery(
    () => props.result.agentId,
    () => flag() && props.canAnswer && props.result.proposed.length > 0
  );
  const apply = useApplyPolicyEntriesMutation();
  // Names a single-method row by its entity and kind, once the catalog loads.
  const hasMethodRow = () =>
    props.result.proposed.some((change) => 'method' in change.target);
  const catalogQuery = usePermissionCatalogQuery(hasMethodRow);
  const methodLabel = (method: string) => {
    if (!catalogQuery.isSuccess) return undefined;
    for (const entity of catalogQuery.data.entities) {
      const found = entity.methods.find((entry) => entry.method === method);
      if (found) return { entityLabel: entity.label, kind: found.kind };
    }
    return undefined;
  };
  const [denied, setDenied] = createSignal(false);
  const policy = () => (policyQuery.isSuccess ? policyQuery.data : undefined);

  const status = (): ProposalStatus => {
    if (denied()) return 'not_changed';
    if (apply.isSuccess) return 'applied';
    const live = policy();
    if (live && isProposalApplied(live, props.result.proposed)) {
      return 'applied';
    }
    return apply.isPending ? 'applying' : 'open';
  };

  const note = () => {
    const lines = props.result.applied.map((change) =>
      t('agentPermissionsChat.appliedNow', {
        target: targetLabel(change.target),
        state: stateName(change.to),
      })
    );
    const live = policy();
    const allowed = live
      ? alreadyAllowedKinds(live, props.result.proposed)
      : [];
    if (allowed.length > 0) {
      lines.push(
        t('agentPermissionsChat.alreadyAllowed', {
          count: allowed.length,
          kinds: kindList(allowed),
        })
      );
    }
    return lines.length > 0 ? lines.join(' ') : undefined;
  };

  const onApply = (states: PermissionState[]) =>
    apply.mutate({
      agentId: props.result.agentId,
      policyId: props.result.policyId,
      set: props.result.proposed.map((change, index) => ({
        target: change.target,
        state: states[index] ?? change.proposed,
      })),
    });

  return (
    <PermissionProposalCard
      agent={props.agent}
      proposed={props.result.proposed}
      status={status()}
      note={note()}
      canAnswer={props.canAnswer}
      owner={props.owner}
      error={apply.isError ? t('agentPermissionsChat.applyFailed') : undefined}
      onApply={onApply}
      onDeny={() => setDenied(true)}
      onEditPermissions={edit()}
      methodLabel={methodLabel}
    />
  );
}
