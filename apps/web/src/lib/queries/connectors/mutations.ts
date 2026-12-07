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
} from '@service-cognition/generated/schemas';
import { useMutation } from '@tanstack/solid-query';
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
type UpdateVariables = Target & { enabled?: boolean; name?: string };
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

type RemoveVariables = Target & {
  /**
   * Told what became of the grant once the removal lands. Runs with the
   * mutation, not its caller: the row that asked is usually gone by then
   * (the removal drops it at once), and with it any `mutate` callback.
   */
  announce?: (removed: RemovedConnector) => void;
  /**
   * Told that the removal failed, once the row is back: the connection
   * still holds its grant, and the user can try again. Runs with the
   * mutation for the same reason as `announce`.
   */
  failed?: () => void;
};

async function removeConnector(variables: RemoveVariables) {
  return await Telemetry.span('connector.remove', async (span) => {
    span.setAttr('connector.kind', variables.key.split('/')[0] ?? '');
    span.setAttr('connector.managed', variables.account !== undefined);
    const { key, account } = variables;
    const removed = await throwOnErr(
      async () =>
        await cognitionApiServiceClient.removeConnector(
          account === undefined ? { key } : { key, account }
        )
    );
    span.setAttr('connector.revocation', removed.revocation);
    return removed;
  });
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
    onSuccess: announceRemoved,
    onError: failRemove,
    onSettled: settleRemove,
  }));
}

function failRemove(
  error: unknown,
  variables: RemoveVariables,
  context: Snapshot | undefined
) {
  rollback(error, variables, context);
  variables.failed?.();
}

function announceRemoved(
  removed: RemovedConnector,
  variables: RemoveVariables
) {
  variables.announce?.(removed);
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
