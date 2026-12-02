import { createBotAvatarUpload } from '@app/features/channel/Bots/createBotAvatarUpload';
import { t } from '@app/lib/i18n';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import { Badge, Button, Tabs, TextField } from '@ui';
import { createSignal, For, Match, Switch, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import {
  type AgentLook,
  PORTRAIT_BACKGROUNDS,
  type PortraitBackground,
  type PortraitColour,
  portraitOf,
  randomLook,
} from '../core/agent-portrait';
import {
  type AgentFace,
  MAX_PROFILE_CHARS,
  PERSONALITY_PRESETS,
  type PersonalityPreset,
} from '../core/character';
import type { FaceStore } from '../primitives/create-agent-creator';
import { AgentFaceAvatar } from './agent-face-avatar';
import { PortraitColourSwatches } from './portrait/colour-swatches';
import { PortraitBanner } from './portrait/portrait-banner';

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

function colourName(colour: PortraitColour): string {
  return match(colour)
    .with('blue', () => t('agentCreator.colourBlue'))
    .with('teal', () => t('agentCreator.colourTeal'))
    .with('magenta', () => t('agentCreator.colourMagenta'))
    .with('amber', () => t('agentCreator.colourAmber'))
    .with('rose', () => t('agentCreator.colourRose'))
    .with('slate', () => t('agentCreator.colourSlate'))
    .exhaustive();
}

function backgroundName(background: PortraitBackground): string {
  return match(background)
    .with('waves', () => t('agentCreator.backgroundWaves'))
    .with('dunes', () => t('agentCreator.backgroundDunes'))
    .with('orbit', () => t('agentCreator.backgroundOrbit'))
    .exhaustive();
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
  // The look the portrait wears, kept while an uploaded picture is shown.
  const [look, setLook] = createSignal<AgentLook>(
    untrack(() =>
      props.face.kind === 'portrait' ? props.face.look : randomLook()
    )
  );
  const pick = (next: AgentLook) => {
    setLook(next);
    props.onFace({ kind: 'portrait', look: next });
  };
  const upload = createBotAvatarUpload((url) =>
    props.onFace({ kind: 'picture', url })
  );

  return (
    <div class="flex flex-col gap-3">
      <WorkInProgressHeading
        title={t('agentCreator.face')}
        hint={t('agentCreator.faceHint')}
      />
      <div class="flex flex-col" data-agent-face-picker>
        <PortraitBanner
          portrait={portraitOf(look())}
          class="h-20 w-full rounded-2xl"
        />
        <div class="-mt-8 flex flex-wrap items-end justify-between gap-3 pl-4">
          <span class="relative block size-16 shrink-0 rounded-full ring-4 ring-(--color-panel)">
            <span class="block size-full overflow-hidden rounded-full">
              <AgentFaceAvatar face={props.face} initial={props.initial} />
            </span>
            <Button
              type="button"
              variant="secondary"
              size="icon-xs"
              class="absolute -right-1 -bottom-1 rounded-full"
              aria-label={t('agentCreator.uploadPicture')}
              tooltip={t('agentCreator.uploadPicture')}
              disabled={upload.uploading()}
              onClick={upload.open}
            >
              <PencilIcon class="size-3" />
            </Button>
          </span>
          <div class="flex min-w-0 flex-wrap items-center justify-end gap-3">
            <PortraitColourSwatches
              label={t('agentCreator.portraitColour')}
              value={look().colour}
              nameOf={colourName}
              onChange={(colour) => pick({ ...look(), colour })}
            />
            <Tabs
              aria-label={t('agentCreator.portraitBackground')}
              size="sm"
              options={PORTRAIT_BACKGROUNDS.map((background) => ({
                value: background,
                label: backgroundName(background),
              }))}
              value={look().background}
              onChange={(background) => pick({ ...look(), background })}
            />
          </div>
        </div>
      </div>
      <Switch>
        <Match when={props.store.kind === 'storing'}>
          <p role="status" class="text-sm text-ink-muted">
            {t('agentCreator.faceStoring')}
          </p>
        </Match>
        <Match when={props.store.kind === 'failed'}>
          <div
            role="alert"
            data-agent-face-failed
            class="flex flex-wrap items-center gap-2 text-sm text-ink"
          >
            <span class="min-w-0 flex-1">{t('agentCreator.faceFailed')}</span>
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
        </Match>
      </Switch>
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
