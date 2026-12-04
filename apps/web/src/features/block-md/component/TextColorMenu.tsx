import { t } from '@app/lib/i18n';
import { TextColorSwatch } from '@core/component/LexicalMarkdown/component/misc/TextColorSwatch';
import type { SelectionData } from '@core/component/LexicalMarkdown/plugins';
import {
  readRecentTextColors,
  rememberTextColor,
} from '@core/component/LexicalMarkdown/plugins/text-color/recentTextColors';
import {
  $applyTextColor,
  choiceColors,
  type SelectedTextColor,
  type TextColorChoice,
} from '@core/component/LexicalMarkdown/plugins/text-color/textColor';
import { textColorLabel } from '@core/component/LexicalMarkdown/plugins/text-color/textColorLabels';
import { useUserId } from '@core/context/user';
import { TEXT_COLORS, type TextColor } from '@macro-inc/lexical-core';
import { Dropdown, Hotkey, SingleSelectCheck } from '@ui';
import type { LexicalEditor } from 'lexical';
import { createMemo, createSignal, For, Show } from 'solid-js';

const COLORS: Array<TextColor | null> = [null, ...TEXT_COLORS];

/** The color of this kind on the selection; null is Default. */
function selectedColor(
  selection: SelectionData | undefined,
  kind: TextColorChoice['kind']
): SelectedTextColor {
  if (!selection) return null;
  return kind === 'text' ? selection.textColor : selection.backgroundColor;
}

/** A palette color to preview on the menu button, if the selection has one. */
function previewColor(color: SelectedTextColor): TextColor | undefined {
  return color === null || color === 'mixed' ? undefined : color;
}

/**
 * The selection toolbar's color menu: the colors last applied, then text
 * colors and background colors. Choosing one colors the selected text and
 * is remembered for Cmd+Shift+H.
 */
export function TextColorMenu(props: {
  editor: LexicalEditor | undefined;
  selection: SelectionData | undefined;
  disabled: boolean;
  onCloseAutoFocus: () => void;
}) {
  const userId = useUserId();
  const [open, setOpen] = createSignal(false);

  // Read on open: another document may have applied a color since.
  const recent = createMemo(() => {
    const user = userId();
    if (!open() || !user) return [];
    return readRecentTextColors(user);
  });

  const apply = (choice: TextColorChoice) => {
    props.editor?.update(() => {
      $applyTextColor(choice);
    });
    const user = userId();
    if (user) rememberTextColor(user, choice);
  };

  const ColorItem = (itemProps: {
    choice: TextColorChoice;
    showShortcut?: boolean;
  }) => {
    const active = () =>
      selectedColor(props.selection, itemProps.choice.kind) ===
      itemProps.choice.color;
    return (
      <Dropdown.Item
        onSelect={() => apply(itemProps.choice)}
        role="menuitemradio"
        aria-checked={active()}
      >
        <TextColorSwatch colors={choiceColors(itemProps.choice)} />
        <span class="flex-1 truncate">{textColorLabel(itemProps.choice)}</span>
        <Show when={itemProps.showShortcut}>
          <Hotkey shortcut="shift+cmd+h" theme="subtle" />
        </Show>
        <SingleSelectCheck active={active()} />
      </Dropdown.Item>
    );
  };

  return (
    <Dropdown open={open()} onOpenChange={setOpen}>
      <Dropdown.Trigger
        variant="ghost"
        size="icon-sm"
        tooltip={{ content: t('markdownEditor.color') }}
        aria-label={t('markdownEditor.color')}
        disabled={props.disabled}
        tabIndex={-1}
      >
        <TextColorSwatch
          colors={{
            text: previewColor(selectedColor(props.selection, 'text')),
            background: previewColor(
              selectedColor(props.selection, 'background')
            ),
          }}
        />
      </Dropdown.Trigger>
      <Show when={!props.disabled}>
        <Dropdown.Content
          class="max-h-[min(32rem,var(--kb-popper-content-available-height))] min-w-48 max-w-72 overflow-y-auto"
          onCloseAutoFocus={props.onCloseAutoFocus}
        >
          <Show when={recent().length > 0}>
            <Dropdown.Group>
              <Dropdown.GroupLabel>
                {t('markdownEditor.lastUsedColors')}
              </Dropdown.GroupLabel>
              <For each={recent()}>
                {(choice, index) => (
                  <ColorItem choice={choice} showShortcut={index() === 0} />
                )}
              </For>
            </Dropdown.Group>
          </Show>
          <Dropdown.Group>
            <Dropdown.GroupLabel>
              {t('markdownEditor.textColor')}
            </Dropdown.GroupLabel>
            <For each={COLORS}>
              {(color) => <ColorItem choice={{ kind: 'text', color }} />}
            </For>
          </Dropdown.Group>
          <Dropdown.Group>
            <Dropdown.GroupLabel>
              {t('markdownEditor.backgroundColor')}
            </Dropdown.GroupLabel>
            <For each={COLORS}>
              {(color) => <ColorItem choice={{ kind: 'background', color }} />}
            </For>
          </Dropdown.Group>
        </Dropdown.Content>
      </Show>
    </Dropdown>
  );
}
