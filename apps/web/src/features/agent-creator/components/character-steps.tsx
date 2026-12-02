import { t } from '@app/lib/i18n';
import { Badge, Button, RadioGroup, TextField } from '@ui';
import { For, type JSX } from 'solid-js';
import { match } from 'ts-pattern';
import {
  AGENT_FACE_PRESETS,
  type AgentFace,
  type AgentFacePreset,
  MAX_PROFILE_CHARS,
  PERSONALITY_PRESETS,
  type PersonalityPreset,
} from '../core/character';
import { AgentFaceAvatar } from './agent-face-avatar';

/** A character step's heading, marked as work in progress. */
function WorkInProgressHeading(props: { title: string; hint: string }) {
  return (
    <div class="flex flex-col gap-1">
      <div class="flex items-center gap-2">
        <h2 class="text-sm font-medium text-ink">{props.title}</h2>
        <Badge variant="outline" size="xs" data-work-in-progress>
          {t('agentCreator.workInProgress')}
        </Badge>
      </div>
      <p class="text-xs text-ink-muted text-pretty">{props.hint}</p>
    </div>
  );
}

function presetLabel(preset: AgentFacePreset): string {
  return match(preset)
    .with('sky', () => t('agentCreator.faceSky'))
    .with('moss', () => t('agentCreator.faceMoss'))
    .with('ember', () => t('agentCreator.faceEmber'))
    .with('dusk', () => t('agentCreator.faceDusk'))
    .exhaustive();
}

const INITIAL = 'initial';

/** The Face step: the agent's initial, or one of a few preset faces. */
export function FaceStep(props: {
  face: AgentFace;
  onFace: (face: AgentFace) => void;
  initial: string;
}) {
  const choice = () =>
    props.face.kind === 'preset' ? props.face.preset : INITIAL;
  const choose = (value: string) => {
    if (value === INITIAL) return props.onFace({ kind: 'initial' });
    const preset = AGENT_FACE_PRESETS.find((item) => item === value);
    if (preset) props.onFace({ kind: 'preset', preset });
  };
  const option = (
    value: string,
    label: string,
    face: AgentFace
  ): JSX.Element => (
    <RadioGroup.Item value={value} class="flex-col items-center gap-2">
      <AgentFaceAvatar face={face} initial={props.initial} size="lg" />
      <RadioGroup.ItemLabel class="text-xs">{label}</RadioGroup.ItemLabel>
      <RadioGroup.ItemControl class="sr-only" />
    </RadioGroup.Item>
  );
  return (
    <div class="flex flex-col gap-3">
      <WorkInProgressHeading
        title={t('agentCreator.face')}
        hint={t('agentCreator.faceHint')}
      />
      <RadioGroup
        variant="cards"
        aria-label={t('agentCreator.face')}
        value={choice()}
        onChange={choose}
        class="grid-cols-3 sm:grid-cols-5"
      >
        {option(INITIAL, t('agentCreator.faceInitial'), { kind: 'initial' })}
        <For each={AGENT_FACE_PRESETS}>
          {(preset) =>
            option(preset, presetLabel(preset), { kind: 'preset', preset })
          }
        </For>
      </RadioGroup>
    </div>
  );
}

/** The Role step: what the agent is responsible for, in the admin's words. */
export function RoleStep(props: {
  role: string;
  onRole: (role: string) => void;
}) {
  return (
    <div class="flex flex-col gap-3">
      <WorkInProgressHeading
        title={t('agentCreator.role')}
        hint={t('agentCreator.roleHint')}
      />
      <TextField value={props.role} onChange={props.onRole}>
        <TextField.TextArea
          aria-label={t('agentCreator.role')}
          placeholder={t('agentCreator.rolePlaceholder')}
          maxLength={MAX_PROFILE_CHARS}
          rows={4}
          autoResize
        />
      </TextField>
    </div>
  );
}

function personalityText(preset: PersonalityPreset): {
  label: string;
  text: string;
} {
  return match(preset)
    .with('concise', () => ({
      label: t('agentCreator.personalityConcise'),
      text: t('agentCreator.personalityConciseText'),
    }))
    .with('friendly', () => ({
      label: t('agentCreator.personalityFriendly'),
      text: t('agentCreator.personalityFriendlyText'),
    }))
    .with('thorough', () => ({
      label: t('agentCreator.personalityThorough'),
      text: t('agentCreator.personalityThoroughText'),
    }))
    .exhaustive();
}

/**
 * The Personality step: how the agent behaves and talks. A preset fills the
 * field with a start the admin can edit.
 */
export function PersonalityStep(props: {
  personality: string;
  onPersonality: (personality: string) => void;
}) {
  return (
    <div class="flex flex-col gap-3">
      <WorkInProgressHeading
        title={t('agentCreator.personality')}
        hint={t('agentCreator.personalityHint')}
      />
      <div class="flex flex-wrap gap-2">
        <For each={PERSONALITY_PRESETS}>
          {(preset) => {
            const { label, text } = personalityText(preset);
            return (
              <Button
                type="button"
                variant="secondary"
                size="sm"
                aria-pressed={props.personality === text}
                onClick={() => props.onPersonality(text)}
              >
                {label}
              </Button>
            );
          }}
        </For>
      </div>
      <TextField value={props.personality} onChange={props.onPersonality}>
        <TextField.TextArea
          aria-label={t('agentCreator.personality')}
          placeholder={t('agentCreator.personalityPlaceholder')}
          maxLength={MAX_PROFILE_CHARS}
          rows={4}
          autoResize
        />
      </TextField>
    </div>
  );
}
