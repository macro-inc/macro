import { fireAndForget } from '@core/util/fireAndForget';
import { TeamRole } from '@service-auth/generated/schemas/teamRole';
import { confirmDialog } from '@ui';
import { Show } from 'solid-js';
import {
  SettingsCard,
  SettingsPage,
  SettingsSection,
} from '../../settings/primitives';
import { TeamMemberRoster } from '../../settings/TeamMembers';
import { joinEndsPlanWarning } from '../../team-invitations/confirm-join-team';
import {
  InviteAction,
  InviteMessage,
} from '../../team-invitations/invite-card';
import { LAB_OWNER_ID, LAB_TEAM_NAME } from '../core/billing-simulation';
import type { BillingLab } from '../create-billing-lab';

/**
 * Team settings › Members as the team's owner sees it: the real person rows,
 * ⋯ menus and removal confirmation, over the lab's roster. Invites, agents
 * and invite settings are left out; they don't touch billing.
 */
export function TeamSettingsPreview(props: { lab: BillingLab }) {
  const lab = props.lab;
  return (
    <SettingsPage
      title="Members"
      description={`Invite people to ${LAB_TEAM_NAME} and manage their roles.`}
    >
      <SettingsSection>
        <SettingsCard>
          <TeamMemberRoster
            members={lab.team.members()}
            viewerId={LAB_OWNER_ID}
            viewerRole={TeamRole.owner}
            isOwner
            seats={lab.team.seats()}
            onRoleChange={lab.team.changeRole}
            crm={{
              manage: false,
              access: undefined,
              pending: false,
              onChange: () => {},
            }}
            remove={{ pending: lab.pending(), run: lab.team.remove }}
          />
        </SettingsCard>
      </SettingsSection>
    </SettingsPage>
  );
}

/**
 * The page a team's invite link opens, with the warning the app shows before
 * joining ends a personal plan.
 */
export function TeamInvitePreview(props: { lab: BillingLab }) {
  const lab = props.lab;
  const join = async () => {
    const { invite, tier } = lab.state();
    if (!invite || tier === 'free') return;
    const confirmed = await confirmDialog(
      joinEndsPlanWarning({ plan: tier, teamName: invite.teamName })
    );
    if (confirmed) await lab.joinInvite();
  };
  return (
    <div class="mx-auto flex h-full w-full max-w-sm flex-col items-center justify-center px-4 text-center">
      <Show
        when={lab.state().invite}
        fallback={
          <p class="text-sm text-ink-muted">
            The invite was accepted. Open Billing settings to see the result.
          </p>
        }
      >
        {(invite) => (
          <InviteMessage
            title={`Join ${invite().teamName}`}
            body={
              <>
                You've been invited to join{' '}
                <span class="text-ink">{invite().teamName}</span> on Macro.
              </>
            }
          >
            <InviteAction
              label="Join Team"
              pending={lab.pending()}
              disabled={lab.pending()}
              onClick={() => fireAndForget(join(), 'billing-lab')}
            />
          </InviteMessage>
        )}
      </Show>
    </div>
  );
}
