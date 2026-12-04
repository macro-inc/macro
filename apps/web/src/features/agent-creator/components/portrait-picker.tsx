import { createBotAvatarUpload } from '@app/features/channel/Bots/createBotAvatarUpload';
import { t } from '@app/lib/i18n';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import {
  type AgentLook,
  PORTRAIT_BACKGROUNDS,
  type PortraitBackground,
  type PortraitColour,
  portraitOf,
} from '@macro-inc/agent-portrait';
import { Button, Tabs } from '@ui';
import { createSignal, untrack } from 'solid-js';
import { match } from 'ts-pattern';
import { randomLook } from '../core/agent-portrait';
import type { AgentFace } from '../core/character';
import { AgentFaceAvatar } from './agent-face-avatar';
import { PortraitColourSwatches } from './portrait/colour-swatches';
import { PortraitBanner } from './portrait/portrait-banner';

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
 * The portrait editor (#12978, by Jacob): a banner and the portrait in the
 * picked colour and background, or a picture the admin uploads instead. The
 * creator's Face step and a teammate's sidebar both use it.
 */
export function PortraitPicker(props: {
  face: AgentFace;
  onFace: (face: AgentFace) => void;
  initial: string;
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
        {/* On touch the pencil's larger button hangs below the portrait: the
            colours start clear of it. */}
        <div class="flex min-w-0 flex-wrap items-center justify-end gap-3 touch:pt-8">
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
  );
}
