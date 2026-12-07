import { t } from '@app/lib/i18n';
import { Badge, Button, cn, TextField } from '@ui';
import { For } from 'solid-js';
import { match } from 'ts-pattern';
import {
  type AgentFace,
  type FaceStore,
  MAX_PROFILE_CHARS,
  PERSONALITY_PRESETS,
  type PersonalityPreset,
} from '../core/character';
import { PortraitPicker } from './portrait-picker';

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

/**
 * The Face step, as the agents view's New agent dialog draws it (#12978, by
 * Jacob): a banner and the portrait in the picked colour and background, or
 * a picture the admin uploads instead.
 */
export function FaceStep(props: {
  face: AgentFace;
  onFace: (face: AgentFace) => void;
  initial: string;
  /** Storing the face as the agent's picture, which Next starts. */
  store: FaceStore;
  onRetry: () => void;
  onSkip: () => void;
}) {
  const failed = () => props.store.kind === 'failed';
  return (
    <div class="flex flex-col gap-3">
      <WorkInProgressHeading
        title={t('agentCreator.face')}
        hint={t('agentCreator.faceHint')}
      />
      <PortraitPicker
        face={props.face}
        onFace={props.onFace}
        initial={props.initial}
      />
      {/*
        A failed save's space is always kept, so it showing moves nothing.
        Saving says so on the footer's Next.
      */}
      <div role="alert">
        <div
          data-agent-face-failed={failed() ? '' : undefined}
          class={cn(
            'flex flex-wrap items-center gap-2 text-sm text-ink',
            !failed() && 'invisible'
          )}
          inert={!failed()}
        >
          <span class="grow">{t('agentCreator.faceFailed')}</span>
          <div class="flex flex-wrap items-center gap-2">
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => props.onRetry()}
            >
              {t('agentCreator.tryAgain')}
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={() => props.onSkip()}
            >
              {t('agentCreator.faceSkip')}
            </Button>
          </div>
        </div>
      </div>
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
        {/* A fixed height, so the card keeps its; longer text scrolls. */}
        <TextField.TextArea
          aria-label={t('agentCreator.role')}
          placeholder={t('agentCreator.rolePlaceholder')}
          maxLength={MAX_PROFILE_CHARS}
          rows={4}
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
        />
      </TextField>
    </div>
  );
}
