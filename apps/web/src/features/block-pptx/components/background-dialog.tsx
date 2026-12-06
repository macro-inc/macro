/**
 * Format Background, as a dialog like Google Slides' Background: the
 * slide's fill (following its layout, none, a color or a gradient), applied
 * live to the selected slides, with Apply to all and Done. The Format pane
 * shows the same fields while nothing is selected, as PowerPoint's does.
 */

import X from '@icon/system/regular/x.svg';
import { Button } from '@ui/components/Button';
import { Dialog } from '@ui/components/Dialog';
import { Show } from 'solid-js';
import { mergeFill, transparencyOf } from '../core/fill';
import { FillControls } from './fill-controls';
import type { PaneColors } from './pane-controls';
import type { RibbonEnv } from './ribbon/ribbon';

/**
 * The slide's background fill and Apply to all: the body of the Format
 * Background dialog, and of the Format pane while nothing is selected.
 */
export function BackgroundFields(props: { env: RibbonEnv }) {
  const env = props.env;
  const background = () => env.slide()?.background;
  const colors = (): PaneColors => ({
    themeColors: env.deck()?.themeColors ?? [],
    themeGrid: env.themeGrid(),
    standard: env.standardColors,
  });
  return (
    <Show when={env.slide()?.id} keyed>
      <div class="flex flex-col gap-2">
        <FillControls
          colors={colors()}
          kind={background()?.kind}
          color={background()?.color}
          transparency={transparencyOf(background()?.alpha)}
          gradient={{
            linear: background()?.gradient?.angle !== undefined,
            start: background()?.gradient?.colors[0],
            end: background()?.gradient?.colors.at(-1),
            angle: background()?.gradient?.angle,
          }}
          inherited={background()?.own === false}
          allowReset
          disabled={env.readonly()}
          registerPending={env.commands.registerPending}
          apply={(patch, group) =>
            // Each selected slide keeps its own fill but for the edit.
            env.commands.setBackgroundEach(
              (bg) => patch && mergeFill(patch, bg ?? {}),
              group
            )
          }
        />
      </div>
    </Show>
  );
}

/** Applies the current slide's background to every slide. */
export function ApplyBackgroundToAll(props: { env: RibbonEnv }) {
  return (
    <Button
      size="sm"
      variant="secondary"
      disabled={
        props.env.readonly() || !props.env.commands.canApplyBackgroundToAll()
      }
      data-testid="pptx-background-apply-all"
      onClick={() => props.env.commands.applyBackgroundToAll()}
    >
      Apply to all
    </Button>
  );
}

export function BackgroundDialog(props: {
  env: RibbonEnv;
  onClose: () => void;
}) {
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && props.onClose()}
      class="w-[min(360px,94vw)]"
    >
      <div
        class="relative flex flex-col gap-4 p-4"
        data-testid="pptx-background-dialog"
      >
        <Dialog.Title class="font-semibold text-ink text-sm">
          Format background
        </Dialog.Title>
        <BackgroundFields env={props.env} />
        <div class="flex justify-end gap-2">
          <ApplyBackgroundToAll env={props.env} />
          <Button
            size="sm"
            variant="primary"
            data-testid="pptx-background-done"
            onClick={props.onClose}
          >
            Done
          </Button>
        </div>
        {/* The shared close button, which a phone's drawer leaves out: it
            closes by its handle. */}
        <Dialog.CloseButton
          as={Button}
          aria-label="Close"
          tooltip="Close"
          size="icon-sm"
          variant="ghost"
          class="absolute top-3 right-3"
        >
          <X class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
        </Dialog.CloseButton>
      </div>
    </Dialog>
  );
}
