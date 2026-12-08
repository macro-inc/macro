import { t } from '@app/lib/i18n';
import { TextField } from '@ui';
import { Show } from 'solid-js';
import { match } from 'ts-pattern';
import { MAX_AGENT_NAME_CHARS } from '../core/agent-draft';
import type { AgentFace } from '../core/character';
import { AgentFaceAvatar } from './agent-face-avatar';

/**
 * The Name step: the agent's name beside the initial its avatar shows. The
 * field marks itself once Next was pressed with no name, and at once when
 * the name is too long.
 */
export function NameStep(props: {
  name: string;
  onName: (name: string) => void;
  problem: 'name' | 'name_too_long' | undefined;
  /** Next was pressed: an empty name says so. */
  asked: boolean;
  face: AgentFace;
  /** The letter the agent's avatar draws for a name. */
  initialOf: (name: string) => string;
  ref?: (input: HTMLInputElement) => void;
}) {
  const shownProblem = () =>
    props.problem === 'name_too_long' || props.asked
      ? props.problem
      : undefined;
  // The same letter the avatar shows once the agent is added; while the field
  // is empty, the letter of "New agent", as the header and list show it.
  const initial = () =>
    props.initialOf(props.name.trim() || t('agentCreator.newAgent'));

  return (
    <TextField
      value={props.name}
      onChange={props.onName}
      validationState={shownProblem() ? 'invalid' : 'valid'}
    >
      <div class="flex flex-col gap-3">
        <div class="flex flex-col gap-1">
          <TextField.Label>{t('agentCreator.name')}</TextField.Label>
          <TextField.Description class="text-xs text-ink-muted text-pretty">
            {t('agentCreator.nameHint')}
          </TextField.Description>
        </div>
        <div class="flex items-center gap-3">
          <span class="size-10 shrink-0" data-agent-name-face>
            <AgentFaceAvatar face={props.face} initial={initial()} />
          </span>
          <TextField.Input
            ref={props.ref}
            class="min-w-0 flex-1"
            placeholder={t('agentCreator.namePlaceholder')}
            autocomplete="off"
            required
          />
        </div>
        <Show when={shownProblem()}>
          {(problem) => (
            <TextField.ErrorMessage>
              {match(problem())
                .with('name', () => t('agentCreator.nameRequired'))
                .with('name_too_long', () =>
                  t('agentCreator.nameTooLong', { count: MAX_AGENT_NAME_CHARS })
                )
                .exhaustive()}
            </TextField.ErrorMessage>
          )}
        </Show>
      </div>
    </TextField>
  );
}
