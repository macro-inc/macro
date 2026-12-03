import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { SearchBar } from '@app/components/view-shell/SearchBar';
import { agentCreatorContent } from '@app/features/agent-creator/agent-creator-content';
import { isUpgrade } from '@app/features/paywall/plans';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { enableCrmMemberAccessChanges } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  getDisplayName,
  isAgentAccount,
  macroIdToEmail,
  tryMacroId,
} from '@core/user';
import { debouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { fuzzyFilter } from '@core/util/fuzzy';
import PlusIcon from '@icon/system/regular/plus.svg';
import {
  useAiBillingSummaryQuery,
  useSubscriptionStatusQuery,
} from '@queries/auth';
import { useComputersQuery } from '@queries/computers/computers';
import { queryReadyGate } from '@queries/gate';
import {
  useDeleteTeamInviteMutation,
  useResendTeamInviteMutation,
  useTeamInvitesQuery,
} from '@queries/team/invites';
import {
  useRemoveUserFromTeamMutation,
  useSetTeamMemberPlanMutation,
} from '@queries/team/members';
import {
  usePatchTeamMutation,
  useToggleAutoJoinDomainMutation,
  useToggleNonAdminInvitesMutation,
} from '@queries/team/teams';
import { useRemoveTeamAgentMutation } from '@queries/team-agents/team-agents';
import type { PaidPlan } from '@service-auth/ai-billing-types';
import type { Team as TeamSummary } from '@service-auth/generated/schemas/team';
import type { TeamInviteDetails } from '@service-auth/generated/schemas/teamInviteDetails';
import type { TeamMember } from '@service-auth/generated/schemas/teamMember';
import { TeamRole } from '@service-auth/generated/schemas/teamRole';
import type { TeamAgent } from '@service-auth/team-agents';
import { Key } from '@solid-primitives/keyed';
import { Button, ConfirmDialog, confirmDialog, ToggleSwitch } from '@ui';
import { ResultAsync } from 'neverthrow';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  mapArray,
  Show,
} from 'solid-js';
import { AgentConnectionsDialog } from './components/agent-connections-dialog';
import { AgentVoiceDialog } from './components/agent-voice-dialog';
import { TeamAgentRow } from './components/team-agent-row';
import { TeamInviteRow } from './components/team-invite-row';
import { TeamMemberRow } from './components/team-member-row';
import { teamAgentComputer, teamAgentSetupStep } from './core/team-agent-setup';
import { raiseEndsTrial, seatRaiseConfirmation } from './plan-raise';
import {
  SettingsCard,
  SettingsPage,
  SettingsRow,
  SettingsSection,
} from './primitives';
import { useCanInviteAgents } from './primitives/can-invite-agents';
import { useRetryTeamAgentSetup } from './primitives/team-agent-status';
import {
  hasCrmAccess,
  memberEmail,
  memberName,
  sortTeamMembers,
  useTeamAgents,
} from './primitives/team-roster';
import { InviteToTeamDialog, useTeamViewer } from './Team';
import { CopyTeamInviteLinkButton } from './TeamInviteLinkSection';
import {
  canInviteToTeam,
  canRemoveTeamMember,
  isTeamAdminOrOwner,
} from './teamMemberPermissions';
import {
  TeamAgentMenu as MobileTeamAgentMenu,
  TeamMemberMenu as MobileTeamMemberMenu,
} from './views/mobile/team-member-menu';
import {
  type RemovalLock,
  type RoleLock,
  roleName,
  seatPlanName,
  type TeamAgentMenuProps,
  type TeamMemberMenuProps,
} from './views/shared/team-member-menu';
import { TeamAgentMenu, TeamMemberMenu } from './views/team-member-menu';

/**
 * The plan a member's seat is billed at. Until the generated `TeamMember`
 * schema carries `plan`, read it defensively; every seat starts on Pro.
 */
function memberPlan(member: TeamMember): PaidPlan {
  return (member as TeamMember & { plan?: PaidPlan }).plan ?? 'premium';
}

/** A person's ⋯: a menu on desktop, a sheet on touch, as Machines does. */
function MemberMenu(props: TeamMemberMenuProps) {
  return (
    <Show when={isTouchDevice()} fallback={<TeamMemberMenu {...props} />}>
      <MobileTeamMemberMenu {...props} />
    </Show>
  );
}

function AgentMenu(props: TeamAgentMenuProps) {
  return (
    <Show when={isTouchDevice()} fallback={<TeamAgentMenu {...props} />}>
      <MobileTeamAgentMenu {...props} />
    </Show>
  );
}

function MemberName(props: { memberId: string }) {
  const displayName = () => getDisplayName(tryMacroId(props.memberId));
  return <span class="font-medium">{displayName()}</span>;
}

/** What seats a roster shows, on teams billed per seat. */
export type TeamRosterSeats = {
  /** The team bills annually, where Pro isn't sold. */
  annual: boolean;
  /** Pending seat changes by member, as the team read returns them. */
  scheduled: Record<string, { plan: PaidPlan }> | null | undefined;
  /** A seat move is in flight; every plan menu waits for it. */
  pending: boolean;
  /** The subscription's next renewal, when known. */
  renewalDate?: string;
  /** The subscription is in its free trial, which its first seat above Pro
   * ends. */
  trialing: boolean;
  /** Every seat's plan on the team, including rows a filter hides. */
  seatPlans: readonly PaidPlan[];
  /** Applies a move the viewer has confirmed. */
  onChange: (member: TeamMember, plan: PaidPlan) => void;
};

/**
 * Members' person rows: each person's summary line and the ⋯ the viewer can
 * change them from, with the confirmation before a removal. The live page
 * wires it to the team's queries; Billing Lab drives it with fixtures.
 */
export function TeamMemberRoster(props: {
  /** People to list, in order, already filtered. */
  members: TeamMember[];
  viewerId: string | undefined;
  viewerRole: TeamRole | undefined;
  isOwner: boolean;
  /** Seat plans, on teams billed per seat; absent on a free team. */
  seats?: TeamRosterSeats;
  onRoleChange: (member: TeamMember, role: TeamRole) => void;
  crm: {
    manage: boolean;
    access: Record<string, boolean> | undefined;
    pending: boolean;
    onChange: (member: TeamMember, enabled: boolean) => void;
  };
  /** Removes a confirmed member; the dialog closes once it succeeds. */
  remove: { pending: boolean; run: (member: TeamMember) => Promise<void> };
}) {
  const [toRemove, setToRemove] = createSignal<TeamMember | null>(null);
  const isAdminOrOwner = () => isTeamAdminOrOwner(props.viewerRole);

  const crmAccessOf = (member: TeamMember) =>
    hasCrmAccess(member, props.crm.access);
  // The cheaper plan a seat moves to at renewal, if one is scheduled.
  const pendingDowngradeOf = (member: TeamMember): PaidPlan | undefined => {
    const scheduled = props.seats?.scheduled?.[member.user_id]?.plan;
    if (!scheduled || !isUpgrade(scheduled, memberPlan(member))) return;
    return scheduled;
  };

  // One muted line under the name: role, seat plan, and only what differs
  // from the usual (a Max seat dropping to Pro, CRM access turned off).
  const memberSummary = (member: TeamMember) => {
    const plan = memberPlan(member);
    return [
      roleName(member.role),
      props.seats && seatPlanName(plan),
      isAdminOrOwner() &&
        pendingDowngradeOf(member) &&
        t('teamMembers.planAtRenewal', {
          plan: seatPlanName(pendingDowngradeOf(member) ?? plan),
        }),
      props.crm.manage && !crmAccessOf(member) && t('crm.memberAccessOff'),
    ]
      .filter(Boolean)
      .join(' · ');
  };

  const roleLockOf = (member: TeamMember): RoleLock | undefined => {
    if (member.role === TeamRole.owner) return 'owner';
    return props.isOwner ? undefined : 'not-owner';
  };
  const removalLockOf = (member: TeamMember): RemovalLock | undefined => {
    if (canRemoveTeamMember(props.viewerId, props.viewerRole, member)) return;
    return member.role === TeamRole.owner ? 'owner' : 'self';
  };

  // Raising a seat charges the team's card at once, so it asks first; a
  // lower plan waits for renewal and shows as pending with Keep, so it
  // doesn't.
  const changeSeat = async (member: TeamMember, plan: PaidPlan) => {
    const seats = props.seats;
    if (!seats) return;

    const from = memberPlan(member);
    if (isUpgrade(from, plan)) {
      const confirmed = await confirmDialog(
        seatRaiseConfirmation({
          name: memberName(member),
          self: member.user_id === props.viewerId,
          from,
          to: plan,
          interval: seats.annual ? 'year' : 'month',
          renewalDate: seats.renewalDate,
          endsTrial: raiseEndsTrial({
            trialing: seats.trialing,
            to: plan,
            seatPlans: seats.seatPlans,
          }),
        })
      );
      if (!confirmed) return;
    }

    seats.onChange(member, plan);
  };

  const confirmRemoval = async () => {
    const member = toRemove();
    if (!member) return;
    const removed = await ResultAsync.fromPromise(
      props.remove.run(member),
      (error) => error
    );
    if (removed.isOk()) setToRemove(null);
  };

  return (
    <>
      {/* Keyed by person, so a refetch keeps each row and a ⋯ open on it. */}
      <Key each={props.members} by="user_id">
        {(member) => (
          <TeamMemberRow
            userId={member().user_id}
            name={memberName(member())}
            email={memberEmail(member())}
            isCurrentUser={member().user_id === props.viewerId}
            isAgent={isAgentAccount(tryMacroId(member().user_id))}
            summary={memberSummary(member())}
            menu={
              <Show when={isAdminOrOwner()}>
                <MemberMenu
                  name={memberName(member())}
                  email={memberEmail(member())}
                  plan={props.seats ? memberPlan(member()) : undefined}
                  annual={props.seats?.annual ?? false}
                  pendingDowngrade={pendingDowngradeOf(member()) !== undefined}
                  planPending={props.seats?.pending ?? false}
                  onPlanChange={(plan) =>
                    fireAndForget(changeSeat(member(), plan), 'team-settings')
                  }
                  role={member().role}
                  roleLock={roleLockOf(member())}
                  onRoleChange={(role) => props.onRoleChange(member(), role)}
                  manageCrm={props.crm.manage}
                  crmAccess={crmAccessOf(member())}
                  crmPending={props.crm.pending}
                  onCrmAccessChange={(enabled) =>
                    props.crm.onChange(member(), enabled)
                  }
                  removalLock={removalLockOf(member())}
                  onRemove={() => setToRemove(member())}
                />
              </Show>
            }
          />
        )}
      </Key>
      <ConfirmDialog
        open={!!toRemove()}
        onOpenChange={(open) => !open && setToRemove(null)}
        title="Remove Member"
        tone="danger"
        confirmLabel="Remove"
        pending={props.remove.pending}
        onConfirm={() => fireAndForget(confirmRemoval(), 'team-settings')}
        body={
          <>
            Are you sure you want to remove{' '}
            <Show when={toRemove()}>
              {(member) => <MemberName memberId={member().user_id} />}
            </Show>{' '}
            from the team?
          </>
        }
      />
    </>
  );
}

/** Team › Members: the roster, roles and seats, and how people join. */
export function TeamMembers(props: { team: TeamSummary }) {
  const userId = useUserId();
  const {
    teamQuery,
    role: currentUserRole,
    isOwner,
    isAdminOrOwner,
    allowNonAdminInvites,
  } = useTeamViewer(() => props.team);
  const invitesQuery = useTeamInvitesQuery(() => props.team.id);

  const deleteInviteMutation = useDeleteTeamInviteMutation();
  const resendInviteMutation = useResendTeamInviteMutation();
  const removeUserMutation = useRemoveUserFromTeamMutation();
  const patchTeamMutation = usePatchTeamMutation();
  const crmAccessMutation = usePatchTeamMutation();
  const crmAccessChanges = useFeatureFlag(enableCrmMemberAccessChanges);
  const canManageCrm = () => isAdminOrOwner() && crmAccessChanges().enabled;
  const toggleAutoJoinMutation = useToggleAutoJoinDomainMutation();
  const toggleNonAdminInvitesMutation = useToggleNonAdminInvitesMutation();

  const [showCancelInviteModal, setShowCancelInviteModal] =
    createSignal<TeamInviteDetails | null>(null);
  const [showInviteModal, setShowInviteModal] = createSignal(false);
  const layout = useSplitLayout();
  const [agentToRemove, setAgentToRemove] = createSignal<TeamAgent | null>(
    null
  );

  // Agent teammates: listed with their status once the flag is on. Loading
  // is not on, and off leaves the roster exactly as it was.
  const canInviteAgents = useCanInviteAgents(isAdminOrOwner);
  const { enabled: agentsOn, agents } = useTeamAgents(() => props.team.id);
  const removeAgentMutation = useRemoveTeamAgentMutation();
  const agentUserIds = () => agents().map((agent) => agent.userId);
  // The step a new agent's computer is on, read while one is being set up
  // or has failed; any member can read the team's computers.
  const computersQuery = useComputersQuery(() =>
    agents().some(
      (agent) => agent.status === 'provisioning' || agent.status === 'failed'
    )
  );
  const agentSetupStep = (agent: TeamAgent) =>
    agent.status === 'provisioning'
      ? teamAgentSetupStep(
          teamAgentComputer(
            agent,
            computersQuery.isSuccess ? computersQuery.data : undefined
          )
        )
      : undefined;
  const retryAgent = useRetryTeamAgentSetup();
  // Voices are team-admin only on the server, like the rest of agent management.
  const canChangeVoice = () => agentsOn() && isAdminOrOwner();
  const [voiceAgent, setVoiceAgent] = createSignal<TeamAgent>();
  // Losing access closes the dialog for good, not until access returns.
  createEffect(() => {
    if (!canChangeVoice()) setVoiceAgent(undefined);
  });
  // An agent's connections are managed by the person who invited it; the
  // server enforces it and answers 404 to anyone else.
  const canManageConnections = (agent: TeamAgent) =>
    agentsOn() && !!agent.createdBy && agent.createdBy === userId();
  const [connectionsAgent, setConnectionsAgent] = createSignal<TeamAgent>();
  // The dialog shows only while the viewer still manages the agent.
  const managedConnectionsAgent = () => {
    const agent = connectionsAgent();
    return agent && canManageConnections(agent) ? agent : undefined;
  };

  const members = createMemo(() =>
    sortTeamMembers(teamQuery.data?.members ?? [])
  );

  const [memberQuery, setMemberQuery] = createSignal('');
  // The input stays live (`memberQuery`); filtering reads this debounced view so
  // a burst of typing collapses to one O(n) scan instead of one per keystroke.
  const debouncedMemberQuery = debouncedDependent(memberQuery, 120);

  // Resolve each member's display name reactively. `mapArray` keeps one stable
  // name lookup per member (not recreated on every keystroke / re-render), and
  // disposes it when the member leaves the list.
  const memberSearchIndex = mapArray(members, (member) => {
    const macroId = tryMacroId(member.user_id);
    const displayName = () => getDisplayName(macroId);
    const email = macroId ? macroIdToEmail(macroId) : '';
    // Memoized so the lowercased search string is built once (and only rebuilt
    // when the name resolves), not re-allocated for every member on each scan.
    const haystack = createMemo(() =>
      `${displayName()} ${email}`.toLowerCase()
    );
    return { member, haystack };
  });

  // Only worth showing the filter once the list is long enough to scan.
  const showMemberSearch = () => members().length > 5;

  const filteredMembers = createMemo(() => {
    const q = debouncedMemberQuery().trim().toLowerCase();
    if (!q) return members();
    // Shared uFuzzy-backed filter (ranks by relevance, favoring contiguity).
    return fuzzyFilter(q, memberSearchIndex(), (entry) => entry.haystack()).map(
      (entry) => entry.member
    );
  });

  // Agents are team members too; they get their own rows, with status.
  const filteredPeople = () =>
    filteredMembers().filter(
      (member) => !agentUserIds().includes(member.user_id)
    );
  const filteredAgents = createMemo(() => {
    const q = debouncedMemberQuery().trim().toLowerCase();
    if (!q) return agents();
    return fuzzyFilter(q, agents(), (agent) =>
      `${agent.name} ${agent.jobDescription}`.toLowerCase()
    );
  });

  // The team's auto-join domain doubles as the toggle state: a string means
  // auto-join is on for that domain, null/undefined means it's off.
  const autoJoinDomain = () => teamQuery.data?.team.auto_join_domain ?? null;
  const autoJoinDescription = () => {
    const domain = autoJoinDomain();
    return domain
      ? `New sign-ups with an @${domain} email automatically join this team.`
      : "Automatically add new sign-ups whose email matches the team owner's domain.";
  };

  const handleToggleAutoJoin = () => {
    if (!props.team.id || toggleAutoJoinMutation.isPending) return;
    toggleAutoJoinMutation.mutate({ teamId: props.team.id });
  };

  const handleToggleNonAdminInvites = () => {
    if (!props.team.id || toggleNonAdminInvitesMutation.isPending) return;
    toggleNonAdminInvitesMutation.mutate({ teamId: props.team.id });
  };

  // Seat plans only exist on teams billed per seat: enterprise teams, and
  // paying teams, whose shared credits and overage are billed to the owner.
  // The team API does not expose its subscription, so a paying team is
  // recognised from the viewer's billing position: a paid tier whose payer is
  // the team owner and whose seat count spans more than one member (a free-team
  // owner with a personal subscription is billed for exactly one seat). A
  // paying team of one therefore shows no seat menu; its owner moves their own
  // seat from Billing.
  const billingSummary = useAiBillingSummaryQuery();
  const showSeatPlans = () => {
    const team = teamQuery.data?.team;
    if (!team) return false;
    if (team.enterprise) return true;
    return (
      billingSummary.isSuccess &&
      billingSummary.data.tier !== 'free' &&
      billingSummary.data.payer === team.owner_id &&
      billingSummary.data.seats > 1
    );
  };
  // An annual team has no Pro seats. Admins read how it bills from the
  // subscription status; until that answers, every plan is listed and the
  // server refuses one that isn't sold.
  const subscriptionStatus = useSubscriptionStatusQuery({
    enabled: () => showSeatPlans() && isAdminOrOwner(),
  });
  const annualTeam = () =>
    queryReadyGate(subscriptionStatus)
      ? subscriptionStatus.data.interval === 'year'
      : false;
  const setMemberPlanMutation = useSetTeamMemberPlanMutation();
  // Seat moves read and rewrite the subscription's item quantities, so only
  // one may be in flight per team: every plan menu waits while one runs.
  const planMovePending = () => setMemberPlanMutation.isPending;
  const rosterSeats = (): TeamRosterSeats | undefined => {
    if (!showSeatPlans()) return;
    return {
      annual: annualTeam(),
      scheduled: teamQuery.data?.scheduled_seat_plans,
      // The confirmation before a raise names the renewal and whether it
      // ends a trial, so plans wait for the subscription status.
      pending: planMovePending() || subscriptionStatus.isLoading,
      renewalDate: queryReadyGate(subscriptionStatus)
        ? (subscriptionStatus.data.renewalDate ?? undefined)
        : undefined,
      trialing: queryReadyGate(subscriptionStatus)
        ? !!subscriptionStatus.data.trialEnd
        : false,
      seatPlans: members().map(memberPlan),
      onChange: (member, plan) => {
        if (!props.team.id) return;
        setMemberPlanMutation.mutate({
          teamId: props.team.id,
          userId: member.user_id,
          plan,
          from: memberPlan(member),
        });
      },
    };
  };

  const handleRemoveAgent = () => {
    const agent = agentToRemove();
    if (!props.team.id || !agent) return;

    removeAgentMutation.mutate(
      { teamId: props.team.id, userId: agent.userId },
      {
        onSuccess: () => setAgentToRemove(null),
        onError: () =>
          toast.failure(t('teamAgents.removeFailed', { name: agent.name })),
      }
    );
  };

  const handleCancelInvite = () => {
    const invite = showCancelInviteModal();
    if (!props.team.id || !invite) return;

    deleteInviteMutation.mutate(
      { teamId: props.team.id, teamInviteId: invite.id },
      { onSuccess: () => setShowCancelInviteModal(null) }
    );
  };

  return (
    <>
      <SettingsPage
        title="Members"
        description={`Invite people to ${props.team.name} and manage their roles.`}
        actions={
          // Members can invite unless the team has restricted inviting
          // to admins; removals stay admin-only.
          <Show
            when={canInviteToTeam(currentUserRole(), allowNonAdminInvites())}
          >
            {/* A narrow page wraps the invite buttons, as a pair, onto
                their own line. */}
            <div class="flex flex-wrap items-center gap-2">
              {/* A link someone sends themselves gets opened; keep it one
                  click from the page alongside the email invite. */}
              <CopyTeamInviteLinkButton
                teamId={props.team.id}
                class="text-[15px]"
              />
              {/* One button per kind of invite, each opening its flow. */}
              <div class="flex items-center gap-2">
                <Button
                  variant="secondary"
                  class="text-[15px]"
                  onClick={() => setShowInviteModal(true)}
                >
                  <PlusIcon class="size-4" />
                  Invite Human
                </Button>
                <Show when={canInviteAgents()}>
                  <Button
                    variant="secondary"
                    class="text-[15px]"
                    onClick={() =>
                      layout.replaceOrInsertSplit(agentCreatorContent())
                    }
                  >
                    <PlusIcon class="size-4" />
                    Invite Agent
                  </Button>
                </Show>
              </div>
            </div>
          </Show>
        }
      >
        <SettingsSection>
          <Show when={showMemberSearch()}>
            <SearchBar
              size="sm"
              label="Filter members"
              placeholder="Filter members"
              value={memberQuery()}
              onValueChange={setMemberQuery}
              onEscape={() => setMemberQuery('')}
            />
          </Show>

          <Show
            when={
              teamQuery.isSuccess &&
              showSeatPlans() &&
              isAdminOrOwner() &&
              !teamQuery.data?.team.enterprise &&
              // A successful team response omits this field only on lookup failure.
              teamQuery.data?.scheduled_seat_plans == null
            }
          >
            <div
              class="flex items-center gap-2 text-xs text-ink-muted"
              role="status"
            >
              <span>Couldn't load scheduled plan changes.</span>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => teamQuery.refetch()}
              >
                Try again
              </Button>
            </div>
          </Show>

          <Show
            when={!teamQuery.isLoading}
            fallback={
              <SettingsCard>
                <ListSkeleton.Bar class="m-4 h-16 rounded-xl" />
              </SettingsCard>
            }
          >
            <Show
              when={filteredPeople().length + filteredAgents().length > 0}
              fallback={
                <SettingsCard>
                  <div class="px-6 py-8 text-center text-sm text-ink-muted">
                    No members match “{memberQuery()}”
                  </div>
                </SettingsCard>
              }
            >
              {/* Long rosters scroll inside the card so Invite settings
                  below stay in reach. The height cuts a row in half so the
                  list visibly continues. */}
              <SettingsCard class="max-h-[418px] overflow-y-auto! overscroll-contain">
                <TeamMemberRoster
                  members={filteredPeople()}
                  viewerId={userId()}
                  viewerRole={currentUserRole()}
                  isOwner={isOwner()}
                  seats={rosterSeats()}
                  onRoleChange={(member, role) => {
                    if (!props.team.id) return;
                    patchTeamMutation.mutate({
                      teamId: props.team.id,
                      request: {
                        user_role_updates: [
                          { team_user_id: member.user_id, role },
                        ],
                      },
                    });
                  }}
                  crm={{
                    manage: canManageCrm(),
                    access: teamQuery.data?.crm_member_access,
                    pending: crmAccessMutation.isPending,
                    onChange: (member, enabled) => {
                      crmAccessMutation.mutate({
                        teamId: props.team.id,
                        request: {
                          member_crm_access: {
                            user_id: member.user_id,
                            enabled,
                          },
                        },
                      });
                    },
                  }}
                  remove={{
                    pending: removeUserMutation.isPending,
                    run: async (member) => {
                      await removeUserMutation.mutateAsync({
                        teamId: props.team.id,
                        userId: member.user_id,
                      });
                    },
                  }}
                />
                <For each={filteredAgents()}>
                  {(agent) => (
                    <TeamAgentRow
                      agent={agent}
                      menu={
                        <AgentMenu
                          name={agent.name}
                          onChangeVoice={
                            canChangeVoice()
                              ? () => setVoiceAgent(agent)
                              : undefined
                          }
                          cloneBrain={
                            isAdminOrOwner()
                              ? { userId: agent.userId, name: agent.name }
                              : undefined
                          }
                          onConnections={
                            canManageConnections(agent)
                              ? () => setConnectionsAgent(agent)
                              : undefined
                          }
                          onRemove={
                            isAdminOrOwner()
                              ? () => setAgentToRemove(agent)
                              : undefined
                          }
                        />
                      }
                      setupStep={agentSetupStep(agent)}
                      onRetry={
                        isAdminOrOwner() &&
                        agent.status === 'failed' &&
                        agent.computerId
                          ? () =>
                              fireAndForget(
                                retryAgent.run(agent),
                                'team-agent.retry'
                              )
                          : undefined
                      }
                      retrying={retryAgent.pending()}
                    />
                  )}
                </For>
              </SettingsCard>
            </Show>
          </Show>
          <Show when={canManageCrm()}>
            <p class="text-xs text-ink-muted">{t('crm.memberAccessAlways')}</p>
          </Show>
        </SettingsSection>

        <Show
          when={
            // Listing and cancelling invites are admin-only on the server.
            isTeamAdminOrOwner(currentUserRole()) &&
            (invitesQuery.data?.invites?.length ?? 0) > 0
          }
        >
          <SettingsSection title="Pending invites">
            <SettingsCard>
              <For each={invitesQuery.data?.invites ?? []}>
                {(invite) => (
                  <TeamInviteRow
                    invite={invite}
                    canChange={isTeamAdminOrOwner(currentUserRole())}
                    resending={
                      resendInviteMutation.isPending &&
                      resendInviteMutation.variables?.email === invite.email
                    }
                    onResend={() =>
                      resendInviteMutation.mutate({
                        teamId: props.team.id,
                        email: invite.email,
                      })
                    }
                    onCancel={() => setShowCancelInviteModal(invite)}
                  />
                )}
              </For>
            </SettingsCard>
          </SettingsSection>
        </Show>

        <Show when={isAdminOrOwner()}>
          <SettingsSection title="Invite settings">
            <SettingsCard>
              <SettingsRow
                label="Auto-join on domain"
                description={autoJoinDescription()}
                hideDescriptionOnMobile
              >
                <ToggleSwitch
                  size="md"
                  checked={!!autoJoinDomain()}
                  disabled={
                    toggleAutoJoinMutation.isPending || teamQuery.isLoading
                  }
                  onChange={handleToggleAutoJoin}
                />
              </SettingsRow>

              <SettingsRow
                label="Members can invite"
                description="Let every team member invite people. When off, only admins and the owner can send invites."
                hideDescriptionOnMobile
              >
                <ToggleSwitch
                  size="md"
                  checked={allowNonAdminInvites()}
                  disabled={
                    toggleNonAdminInvitesMutation.isPending ||
                    teamQuery.isLoading
                  }
                  onChange={handleToggleNonAdminInvites}
                />
              </SettingsRow>
            </SettingsCard>
          </SettingsSection>
        </Show>
      </SettingsPage>

      <ConfirmDialog
        open={!!agentToRemove()}
        onOpenChange={(open) => !open && setAgentToRemove(null)}
        title={t('teamAgents.removeTitle', {
          name: agentToRemove()?.name ?? '',
        })}
        tone="danger"
        confirmLabel={t('teamAgents.removeConfirm')}
        pending={removeAgentMutation.isPending}
        onConfirm={handleRemoveAgent}
        body={t('teamAgents.removeBody')}
      />
      <ConfirmDialog
        open={!!showCancelInviteModal()}
        onOpenChange={(open) => !open && setShowCancelInviteModal(null)}
        title="Cancel Invitation"
        tone="danger"
        confirmLabel="Cancel Invite"
        cancelLabel="Keep"
        pending={deleteInviteMutation.isPending}
        onConfirm={handleCancelInvite}
        body={
          <>
            Are you sure you want to cancel the invitation for{' '}
            <span class="font-medium">{showCancelInviteModal()?.email}</span>?
          </>
        }
      />

      <AgentVoiceDialog
        teamId={props.team.id}
        agent={canChangeVoice() ? voiceAgent() : undefined}
        onClose={() => setVoiceAgent(undefined)}
      />
      <AgentConnectionsDialog
        agent={managedConnectionsAgent()}
        onClose={() => setConnectionsAgent(undefined)}
      />
      <InviteToTeamDialog
        teamId={props.team.id}
        canManageLink={isAdminOrOwner()}
        open={showInviteModal()}
        onClose={() => setShowInviteModal(false)}
      />
    </>
  );
}
