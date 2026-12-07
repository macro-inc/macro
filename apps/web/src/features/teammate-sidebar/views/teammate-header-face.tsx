import { t } from '@app/lib/i18n';
import { agentInitial } from '@core/user/agent-initial';
import type { TeamAgent } from '@service-auth/team-agents';
import { type JSX, Show } from 'solid-js';
import { useTeammateSidebar } from '../context/teammate-sidebar';
import { createTeammateEdits } from '../primitives/teammate-edits';
import { TeammateFaceDialog } from './shared/teammate-face-dialog';

/**
 * The avatar in a teammate DM's header. For the team's owners and admins it
 * opens the portrait editor, as the face in the sidebar does; for everyone
 * else, and in any other conversation, it is the avatar as it was.
 */
export function TeammateHeaderFace(props: { children: JSX.Element }) {
  const sidebar = useTeammateSidebar();

  return (
    <Show when={sidebar?.teammate()} keyed fallback={props.children}>
      {(agent) => <EditableFace agent={agent}>{props.children}</EditableFace>}
    </Show>
  );
}

function EditableFace(props: { agent: TeamAgent; children: JSX.Element }) {
  const editing = createTeammateEdits(() => props.agent);

  return (
    <Show when={editing.edits()} fallback={props.children}>
      {(edits) => (
        <>
          <button
            type="button"
            data-teammate-header-face
            aria-label={t('teammateSidebar.changePicture', {
              name: props.agent.name,
            })}
            class="flex shrink-0 rounded-full outline-none focus-visible:outline-2 focus-visible:outline-accent"
            onClick={() => edits().onEditFace()}
          >
            <span class="pointer-events-none flex">{props.children}</span>
          </button>
          <TeammateFaceDialog
            open={editing.faceOpen()}
            pictureUrl={editing.pictureUrl()}
            portrait={editing.portrait()}
            initial={agentInitial(props.agent.name)}
            onClose={editing.closeFace}
            onSave={editing.saveFace}
          />
        </>
      )}
    </Show>
  );
}
