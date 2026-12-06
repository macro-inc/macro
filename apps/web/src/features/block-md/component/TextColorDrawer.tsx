import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { TextColorSwatch } from '@core/component/LexicalMarkdown/component/misc/TextColorSwatch';
import type { SelectionData } from '@core/component/LexicalMarkdown/plugins';
import { rememberTextColor } from '@core/component/LexicalMarkdown/plugins/text-color/recentTextColors';
import {
  $applyTextColor,
  choiceColors,
  type TextColorChoice,
} from '@core/component/LexicalMarkdown/plugins/text-color/textColor';
import { textColorLabel } from '@core/component/LexicalMarkdown/plugins/text-color/textColorLabels';
import { useUserId } from '@core/context/user';
import {
  TEXT_COLORS,
  type TextColor,
  type TextColorKind,
} from '@macro-inc/lexical-core';
import { Button } from '@ui';
import {
  $addUpdateTag,
  type LexicalEditor,
  SKIP_DOM_SELECTION_TAG,
} from 'lexical';
import { For } from 'solid-js';

const COLORS: Array<TextColor | null> = [null, ...TEXT_COLORS];

/**
 * The touch selection toolbar's color sheet: a row of swatches for text
 * colors and one for background colors. Each tap colors the selection and
 * leaves the sheet open, so both kinds can be set in one visit.
 */
export function TextColorDrawer(props: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  editor: LexicalEditor;
  selection: SelectionData | undefined;
}) {
  const userId = useUserId();

  const apply = (choice: TextColorChoice) => {
    props.editor.update(() => {
      // Keep the selection in the editor without focusing it, which would
      // raise the keyboard under the sheet.
      $addUpdateTag(SKIP_DOM_SELECTION_TAG);
      $applyTextColor(choice);
    });
    const user = userId();
    if (user) rememberTextColor(user, choice);
  };

  const selected = (kind: TextColorKind) =>
    kind === 'text'
      ? (props.selection?.textColor ?? null)
      : (props.selection?.backgroundColor ?? null);

  const Section = (sectionProps: { kind: TextColorKind; label: string }) => (
    <section class="flex flex-col gap-2">
      <h3 class="text-xs text-ink-extra-muted">{sectionProps.label}</h3>
      <div class="grid grid-cols-5 gap-2">
        <For each={COLORS}>
          {(color) => {
            const choice = { kind: sectionProps.kind, color };
            return (
              <Button
                variant="ghost"
                size="icon-lg"
                aria-label={textColorLabel(choice)}
                aria-pressed={selected(sectionProps.kind) === color}
                onClick={() => apply(choice)}
              >
                <TextColorSwatch
                  colors={choiceColors(choice)}
                  class="size-6 text-sm"
                />
              </Button>
            );
          }}
        </For>
      </div>
    </section>
  );

  return (
    <MobileDrawer
      side="bottom"
      open={props.open}
      onOpenChange={props.onOpenChange}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content>
          <MobileDrawer.Handle />
          <MobileDrawer.Title class="px-6 pb-3 text-sm font-medium">
            {t('markdownEditor.color')}
          </MobileDrawer.Title>
          <MobileDrawer.ScrollBody>
            <div class="flex flex-col gap-4 px-6 pb-6">
              <Section kind="text" label={t('markdownEditor.textColor')} />
              <Section
                kind="background"
                label={t('markdownEditor.backgroundColor')}
              />
            </div>
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
