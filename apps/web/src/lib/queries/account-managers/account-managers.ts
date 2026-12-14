import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type { AccountManagerActivity } from '@service-storage/generated/schemas/accountManagerActivity';
import type { AccountManagerDecision } from '@service-storage/generated/schemas/accountManagerDecision';
import type { AccountManagerGrant } from '@service-storage/generated/schemas/accountManagerGrant';
import type { AccountManagerHistory } from '@service-storage/generated/schemas/accountManagerHistory';
import type { AccountManagerRole } from '@service-storage/generated/schemas/accountManagerRole';
import type { AccountManagerScope } from '@service-storage/generated/schemas/accountManagerScope';
import type { AgentAccountManagement } from '@service-storage/generated/schemas/agentAccountManagement';
import type { TeamAccountManagers } from '@service-storage/generated/schemas/teamAccountManagers';
import { useInfiniteQuery, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { accountManagerKeys } from './keys';

function storeGrant(grant: AccountManagerGrant) {
  queryClient.setQueryData(accountManagerKeys.grant(grant.id).queryKey, grant);
  return Promise.all([
    queryClient.invalidateQueries({
      queryKey: accountManagerKeys.list.queryKey,
    }),
    queryClient.invalidateQueries({
      queryKey: accountManagerKeys.pair._def,
    }),
    queryClient.invalidateQueries({
      queryKey: accountManagerKeys.history.queryKey,
    }),
  ]);
}

function accountManagersOptions() {
  return {
    queryKey: accountManagerKeys.list.queryKey,
    queryFn: () => throwOnErr(() => storageServiceClient.listAccountManagers()),
  };
}

export function useAccountManagersQuery() {
  return useQuery(accountManagersOptions);
}

function accountManagerHistoryOptions() {
  return {
    queryKey: accountManagerKeys.history.queryKey,
    queryFn: ({ pageParam }: { pageParam: string | undefined }) =>
      throwOnErr(() =>
        storageServiceClient.listAccountManagerHistory({ cursor: pageParam })
      ),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (page: AccountManagerHistory) =>
      page.nextCursor ?? undefined,
  };
}

/** Every grant event on the viewer's account, newest first, a page at a time. */
export function useAccountManagerHistoryQuery() {
  return useInfiniteQuery(accountManagerHistoryOptions);
}

function accountManagerActivityOptions(id: string) {
  return {
    queryKey: accountManagerKeys.activity(id).queryKey,
    queryFn: ({ pageParam }: { pageParam: string | undefined }) =>
      throwOnErr(() =>
        storageServiceClient.listAccountManagerActivity({
          id,
          cursor: pageParam,
        })
      ),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (page: AccountManagerActivity) =>
      page.nextCursor ?? undefined,
    // The manager keeps acting while the list is open elsewhere.
    staleTime: 0,
  };
}

/** The requests one grant's credential made, newest first, a page at a time. */
export function useAccountManagerActivityQuery(id: Accessor<string>) {
  return useInfiniteQuery(() => accountManagerActivityOptions(id()));
}

function teamAccountManagersOptions() {
  return {
    queryKey: accountManagerKeys.team.queryKey,
    queryFn: () =>
      throwOnErr(() => storageServiceClient.getTeamAccountManagers()),
  };
}

/**
 * The team's account manager switch and the grants on its members. Team
 * admins and owners only: the server answers anyone else with a 403.
 */
export function useTeamAccountManagersQuery() {
  return useQuery(teamAccountManagersOptions);
}

export function useSetTeamAccountManagersMutation() {
  return useMutation(() => ({
    mutationFn: (vars: { enabled: boolean }) =>
      throwOnErr(() => storageServiceClient.setTeamAccountManagers(vars)),
    onSuccess: (team: TeamAccountManagers) => {
      queryClient.setQueryData(accountManagerKeys.team.queryKey, team);
      // Turning it off revokes grants, the admin's own included.
      return Promise.all([
        queryClient.invalidateQueries({
          queryKey: accountManagerKeys.list.queryKey,
        }),
        queryClient.invalidateQueries({
          queryKey: accountManagerKeys.history.queryKey,
        }),
      ]);
    },
  }));
}

/**
 * Turn an agent teammate's multiple account management on or off, and put
 * the result in the team view. Its owner or a team admin only.
 */
export function useSetAgentAccountManagementMutation() {
  return useMutation(() => ({
    mutationFn: (vars: {
      agentId: string;
      multipleAccountManagement: boolean;
    }) =>
      throwOnErr(() => storageServiceClient.setAgentAccountManagement(vars)),
    onSuccess: (setting: AgentAccountManagement) => {
      queryClient.setQueryData(
        accountManagerKeys.team.queryKey,
        (team: TeamAccountManagers | undefined) =>
          team && {
            ...team,
            agents: (team.agents ?? []).map((agent) =>
              agent.agentUserId === setting.agentUserId ? setting : agent
            ),
          }
      );
    },
  }));
}

function accountManagerGrantOptions(id: string) {
  return {
    queryKey: accountManagerKeys.grant(id).queryKey,
    queryFn: () =>
      throwOnErr(() => storageServiceClient.getAccountManagerGrant({ id })),
    retry: false,
    // The other account changes this grant, so a cached status can be wrong
    // when a card or the approval link opens.
    staleTime: 0,
  };
}

export function useAccountManagerGrantQuery(id: Accessor<string>) {
  return useQuery(() => accountManagerGrantOptions(id()));
}

function accountManagerPairOptions(counterpartyId: string) {
  return {
    queryKey: accountManagerKeys.pair(counterpartyId).queryKey,
    queryFn: () =>
      throwOnErr(() =>
        storageServiceClient.getAccountManagerPair({ counterpartyId })
      ),
    // The other account changes the pair's grant.
    staleTime: 0,
  };
}

/** `{ grant }`: the newest grant between the viewer and `counterpartyId`, or `null`. */
export function useAccountManagerPairQuery(counterpartyId: Accessor<string>) {
  return useQuery(() => accountManagerPairOptions(counterpartyId()));
}

export function useRequestAccountManagerMutation() {
  return useMutation(() => ({
    mutationFn: (vars: {
      counterpartyId: string;
      callerRole: AccountManagerRole;
    }) => throwOnErr(() => storageServiceClient.requestAccountManager(vars)),
    onSuccess: storeGrant,
  }));
}

export function useRespondToAccountManagerRequestMutation() {
  return useMutation(() => ({
    mutationFn: (vars: {
      id: string;
      decision: AccountManagerDecision;
      scopes?: AccountManagerScope[];
    }) =>
      throwOnErr(() =>
        storageServiceClient.respondToAccountManagerRequest(vars)
      ),
    onSuccess: storeGrant,
  }));
}

/** The managed person changes what an approved or active grant reaches. */
export function useSetAccountManagerScopesMutation() {
  return useMutation(() => ({
    mutationFn: (vars: { id: string; scopes: AccountManagerScope[] }) =>
      throwOnErr(() => storageServiceClient.setAccountManagerScopes(vars)),
    onSuccess: storeGrant,
  }));
}

export function useRenewAccountManagerGrantMutation() {
  return useMutation(() => ({
    mutationFn: (vars: { id: string }) =>
      throwOnErr(() => storageServiceClient.renewAccountManagerGrant(vars)),
    onSuccess: storeGrant,
  }));
}

export function useRevokeAccountManagerGrantMutation() {
  return useMutation(() => ({
    mutationFn: (vars: { id: string }) =>
      throwOnErr(() => storageServiceClient.revokeAccountManagerGrant(vars)),
    onSuccess: storeGrant,
  }));
}
