import type { AgentFace } from '@app/features/agent-creator/core/character';
import { storeFace } from '@app/features/agent-creator/queries/store-face';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useProfilePictureUrl } from '@core/signal/profilePicture';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { useIsTeamAdmin } from '@queries/team/teams';
import { useUpdateTeamAgentMutation } from '@queries/team-agents/team-agents';
import type { TeamAgent, UpdateTeamAgent } from '@service-auth/team-agents';
import { createSignal } from 'solid-js';
import type { TeammateIdentityEdits } from '../components/teammate-identity';

/**
 * What a team's owners and admins can change about a teammate from its
 * sidebar and its DM's header: the face (through the creator's portrait
 * editor, kept as its picture), the name and the role. `edits` is undefined
 * for everyone else, who sees all of it read only.
 */
export function createTeammateEdits(agent: () => TeamAgent) {
  const isTeamAdmin = useIsTeamAdmin();
  const update = useUpdateTeamAgentMutation();
  const [picture] = useProfilePictureUrl(agent().userId);
  const [faceOpen, setFaceOpen] = createSignal(false);

  const send = (
    request: UpdateTeamAgent,
    target: Pick<TeamAgent, 'teamId' | 'userId'> = agent()
  ) =>
    update.mutateAsync({
      teamId: target.teamId,
      userId: target.userId,
      request,
    });

  /** Renames the teammate; rejects so dialog callers can show the error inline. */
  const saveName = async (
    name: string,
    target?: Pick<TeamAgent, 'teamId' | 'userId'>
  ) => {
    await send({ name }, target);
  };

  /** Updates the teammate's role; rejects so dialog callers can show the error inline. */
  const saveRole = async (
    jobDescription: string,
    target?: Pick<TeamAgent, 'teamId' | 'userId'>
  ) => {
    await send({ jobDescription }, target);
  };

  const rename = async (name: string) => {
    const previous = agent().name;
    try {
      await saveName(name);
    } catch {
      toast.failure(t('teammateSidebar.renameFailed', { name: previous }));
    }
  };

  const setRole = async (jobDescription: string) => {
    try {
      await saveRole(jobDescription);
    } catch {
      toast.failure(t('teammateSidebar.roleFailed'));
    }
  };

  /** Stores the face as the teammate's picture; rejects so the editor can say so. */
  const saveFace = (face: AgentFace) =>
    Telemetry.span('team_agent.change_picture', async (span) => {
      span.setAttr('team.id', agent().teamId);
      span.setAttr('team_agent.face', face.kind);
      const avatarUrl = await storeFace(face, span);
      // The look it was drawn from, so the editor reopens on it; an
      // uploaded picture has none.
      await send({
        avatarUrl,
        portrait: face.kind === 'portrait' ? face.look : null,
      });
    });

  const edits = (): TeammateIdentityEdits | undefined => {
    if (!isTeamAdmin(agent().teamId)) return undefined;
    return {
      onEditFace: () => setFaceOpen(true),
      onRename: (name) => fireAndForget(rename(name), 'team-agent.rename'),
      onRoleChange: (role) => fireAndForget(setRole(role), 'team-agent.role'),
    };
  };

  return {
    edits,
    faceOpen,
    closeFace: () => setFaceOpen(false),
    saveFace,
    saveName,
    saveRole,
    /** The teammate's picture now, which the editor starts from. */
    pictureUrl: () => picture() || undefined,
    /** The look its picture was drawn from, when it was drawn here. */
    portrait: () => agent().portrait ?? undefined,
  };
}
