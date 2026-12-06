/**
 * Format Background, as a dialog like Google Slides' Background: the
 * slide's fill (following its layout, none, a color or a gradient), applied
 * live to the selected slides, with Apply to all and Done.
 */

import X from '@icon/system/regular/x.svg';
import { Button } from '@ui/components/Button';
import { Dialog } from '@ui/components/Dialog';
import { Show } from 'solid-js';
import { mergeFill, transparencyOf } from '../core/fill';
import { FillControls } from './fill-controls';
import type { PaneColors } from './pane-controls';
import type { RibbonEnv } from './ribbon/ribbon';

export function BackgroundDialog(props: {
  env: RibbonEnv;
  onClose: () => void;
}) {
  const env = props.env;
  const c = env.commands;
  const background = () => env.slide()?.background;
  const colors = (): PaneColors => ({
    themeColors: env.deck()?.themeColors ?? [],
    themeGrid: env.themeGrid(),
    standard: env.standardColors,
  });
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
              registerPending={c.registerPending}
              apply={(patch, group) =>
                // Each selected slide keeps its own fill but for the edit.
                c.setBackgroundEach(
                  (bg) => patch && mergeFill(patch, bg ?? {}),
                  group
                )
              }
            />
          </div>
        </Show>
        <div class="flex justify-end gap-2">
          <Button
            size="sm"
            variant="secondary"
            disabled={env.readonly() || !c.canApplyBackgroundToAll()}
            data-testid="pptx-background-apply-all"
            onClick={() => c.applyBackgroundToAll()}
          >
            Apply to all
          </Button>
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
