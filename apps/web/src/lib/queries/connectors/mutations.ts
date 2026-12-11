import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { invalidateGithubLinkStatus } from '@queries/auth/github-link';
import { invalidateAllSoup } from '@queries/soup/normalized-cache';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type {
  AddServerRequest,
  Connector,
  RemovedConnector,
  ServerAuthInput,
} from '@service-cognition/generated/schemas';
import { useMutation } from '@tanstack/solid-query';
import { match } from 'ts-pattern';
import {
  dropConnector,
  GITHUB_CONNECTOR_KEY,
  invalidateConnectors,
  patchConnector,
  restoreConnectors,
  upsertConnector,
} from './connectors';

/**
 * Every change names the connector by key and, for an account the viewer
 * manages (an agent teammate), that account; without one it is the viewer's.
 */
type Target = { key: string; account?: string };
type UpdateVariables = Target & {
  enabled?: boolean;
  name?: string;
  auth?: ServerAuthInput;
};
type Snapshot = { previous: Connector[] | undefined };

async function updateConnector(variables: UpdateVariables) {
  await Telemetry.span('connector.update', async (span) => {
    // A server's key holds its URL; record only what kind it is.
    span.setAttr('connector.kind', variables.key.split('/')[0] ?? '');
    span.setAttr('connector.managed', variables.account !== undefined);
    await throwOnErr(
      async () => await cognitionApiServiceClient.updateConnector(variables)
    );
  });
}

function applyUpdate(variables: UpdateVariables): Snapshot {
  return {
    previous: patchConnector(
      variables.key,
      (connector) => ({
        ...connector,
        name: variables.name ?? connector.name,
        // Turning a connection on or off moves only between these two; the
        // server's answer settles anything else on the refetch.
        status:
          variables.enabled === undefined ||
          (connector.status !== 'connected' && connector.status !== 'disabled')
            ? connector.status
            : variables.enabled
              ? 'connected'
              : 'disabled',
      }),
      variables.account
    ),
  };
}

function rollback(
  _error: unknown,
  variables: Target,
  context: Snapshot | undefined
) {
  if (context) restoreConnectors(context.previous, variables.account);
}

async function settleUpdate(
  _result: unknown,
  _error: unknown,
  variables: Target
) {
  await invalidateConnectors(variables.account);
}

/** Turn a connection on or off, or rename it. */
export function useUpdateConnectorMutation() {
  return useMutation(() => ({
    mutationFn: updateConnector,
    onMutate: applyUpdate,
    onError: rollback,
    onSettled: settleUpdate,
  }));
}

async function removeConnector(variables: Target): Promise<RemovedConnector> {
  return await Telemetry.span('connector.remove', async (span) => {
    span.setAttr('connector.kind', variables.key.split('/')[0] ?? '');
    span.setAttr('connector.managed', variables.account !== undefined);
    const removed = await throwOnErr(
      async () => await cognitionApiServiceClient.removeConnector(variables)
    );
    span.setAttr('connector.vendor_revoke', removed.vendorRevoke ?? 'unknown');
    return removed;
  });
}

/**
 * Say what removing a connection did at the vendor, where its source can
 * tell: deleting Macro's connection never revokes access by itself.
 */
function announceRevocation(
  removed: RemovedConnector,
  variables: Target,
  snapshot: Snapshot | undefined
) {
  const name =
    snapshot?.previous?.find((row) => row.key === variables.key)?.name ??
    variables.key.slice(variables.key.indexOf('/') + 1);
  match(removed.vendorRevoke)
    .with('revoked', () =>
      toast.success(t('connectorRemoval.revoked', { name }))
    )
    .with('notRevocable', () =>
      toast.alert(t('connectorRemoval.notRevocable', { name }))
    )
    .with('failed', () => toast.alert(t('connectorRemoval.failed', { name })))
    .otherwise(() => undefined);
}

function applyRemove(variables: Target): Snapshot {
  return { previous: dropConnector(variables.key, variables.account) };
}

async function settleRemove(
  _result: unknown,
  _error: unknown,
  variables: Target
) {
  // Removing the viewer's GitHub unlinks their account, which pull request
  // features and the pull requests listed everywhere read. A teammate's
  // connections change nothing the viewer reads but its own list.
  if (
    variables.account === undefined &&
    variables.key === GITHUB_CONNECTOR_KEY
  ) {
    fireAndForget(invalidateGithubLinkStatus(), 'connectors');
    invalidateAllSoup();
  }
  await invalidateConnectors(variables.account);
}

/**
 * Remove a connection, revoking its grant. Removing the viewer's GitHub
 * unlinks their Macro GitHub account.
 */
export function useRemoveConnectorMutation() {
  return useMutation(() => ({
    mutationFn: removeConnector,
    onMutate: applyRemove,
    onSuccess: announceRevocation,
    onError: rollback,
    onSettled: settleRemove,
  }));
}

type AddVariables = AddServerRequest & { account?: string };

async function addServer(variables: AddVariables) {
  return await Telemetry.span('connector.add_server', async (span) => {
    span.setAttr('connector.managed', variables.account !== undefined);
    return await throwOnErr(
      async () => await cognitionApiServiceClient.addConnectorServer(variables)
    );
  });
}

async function settleAdd(connector: Connector, variables: AddVariables) {
  upsertConnector(connector, variables.account);
  await invalidateConnectors(variables.account);
}

/** Add a server by URL. One at an app's address comes back as that app. */
export function useAddConnectorServerMutation() {
  return useMutation(() => ({
    mutationFn: addServer,
    onSuccess: settleAdd,
  }));
}
