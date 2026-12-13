import type { TextStyleState } from '@core/component/LexicalMarkdown/plugins/text-style/textStyle';
import {
  SET_ALIGNMENT_COMMAND,
  SET_HIGHLIGHT_COMMAND,
  SET_TEXT_COLOR_COMMAND,
} from '@core/component/LexicalMarkdown/plugins/text-style/textStylePlugin';
import type { ValidHotkey } from '@core/hotkey/types';
import CaretDown from '@icon/system/regular/caret-down.svg';
import AlignCenter from '@icon/system/regular/text-align-center.svg';
import AlignLeft from '@icon/system/regular/text-align-left.svg';
import AlignRight from '@icon/system/regular/text-align-right.svg';
import {
  HIGHLIGHT_COLOR_TOKENS,
  type HighlightColorToken,
  highlightColorStyleValue,
  TEXT_COLOR_TOKENS,
  type TextAlignment,
  type TextColorToken,
  textColorStyleValue,
} from '@macro-inc/lexical-core/textStyle';
import { Dropdown, Hotkey, SingleSelectCheck } from '@ui';
import { cn } from '@ui/utils/classname';
import type { LexicalEditor } from 'lexical';
import { type Component, For, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';

type TextStyleMenuProps = {
  editor: LexicalEditor | undefined;
  /** The selection's colors and alignment, or null without a range selection. */
  state: TextStyleState | null;
  disabled: boolean;
  focus: MenuFocus;
  /** The toolbar's narrow layout: the trigger drops its caret. */
  compact: boolean;
};

/**
 * Where focus goes when a toolbar menu closes: back to the editor after a
 * pick or Esc, and left alone after a press outside the menu.
 */
export type MenuFocus = {
  onPointerDownOutside: () => void;
  onFocusOutside: (event: CustomEvent<{ originalEvent: FocusEvent }>) => void;
  onCloseAutoFocus: (event: Event) => void;
};

const COLOR_LABELS: Record<TextColorToken | HighlightColorToken, string> = {
  gray: 'Gray',
  red: 'Red',
  yellow: 'Yellow',
  green: 'Green',
  blue: 'Blue',
  pink: 'Pink',
  purple: 'Purple',
};

/** The yellow highlight has no stored style value; its swatch still needs one. */
const swatchHighlight = (token: HighlightColorToken) =>
  highlightColorStyleValue(token) ?? 'var(--md-highlight-yellow)';

/** A 14px color sample; `md-colors` defines the color variables outside the editor. */
function Swatch(props: { color?: string; class?: string }) {
  return (
    <span
      class={cn('md-colors size-3.5 shrink-0 rounded-[4px]', props.class)}
      style={{ 'background-color': props.color }}
    />
  );
}

function ColorRow(props: {
  label: string;
  checked: boolean;
  swatch: JSX.Element;
  onSelect: () => void;
}) {
  return (
    <Dropdown.Item
      class="h-8"
      closeOnSelect={false}
      role="menuitemradio"
      aria-checked={props.checked}
      onSelect={props.onSelect}
    >
      {props.swatch}
      <span class="flex-1 truncate">{props.label}</span>
      <SingleSelectCheck active={props.checked} />
    </Dropdown.Item>
  );
}

/**
 * The toolbar's **A** button: one popover with the text color group and the
 * highlight group. A pick applies at once and keeps the popover open, so a
 * color and a highlight can both be set.
 */
export function ColorMenu(props: TextStyleMenuProps) {
  const color = () => props.state?.color ?? null;
  const highlight = () => props.state?.highlight ?? null;
  const setColor = (token: TextColorToken | null) =>
    props.editor?.dispatchCommand(SET_TEXT_COLOR_COMMAND, token);
  const setHighlight = (token: HighlightColorToken | null) =>
    props.editor?.dispatchCommand(SET_HIGHLIGHT_COMMAND, token);
  const triggerColor = () => {
    const current = color();
    if (current === null || current === 'mixed') return undefined;
    return textColorStyleValue(current);
  };
  const triggerHighlight = () => {
    const current = highlight();
    if (current === null || current === 'mixed') return undefined;
    return swatchHighlight(current);
  };

  return (
    <Dropdown modal={false}>
      <Dropdown.Trigger
        variant="ghost"
        size="sm"
        aria-label="Text color and highlight"
        tooltip={{ content: 'Color', shortcut: 'shift+cmd+h' }}
        disabled={props.disabled}
        class="gap-0.5 px-1.5"
      >
        <span
          class="md-colors flex size-4 items-center justify-center rounded-[4px] font-medium leading-none"
          style={{
            color: triggerColor(),
            'background-color': triggerHighlight(),
          }}
        >
          A
        </span>
        <Show when={!props.compact}>
          <CaretDown class="size-3 shrink-0" />
        </Show>
      </Dropdown.Trigger>
      <Dropdown.Content
        class="max-h-(--kb-popper-content-available-height) w-50 overflow-y-auto"
        {...props.focus}
      >
        <Dropdown.Group>
          <Dropdown.GroupLabel>Text</Dropdown.GroupLabel>
          <ColorRow
            label="Default"
            checked={color() === null}
            swatch={<Swatch class="bg-ink" />}
            onSelect={() => setColor(null)}
          />
          <For each={TEXT_COLOR_TOKENS}>
            {(token) => (
              <ColorRow
                label={COLOR_LABELS[token]}
                checked={color() === token}
                swatch={<Swatch color={textColorStyleValue(token)} />}
                onSelect={() => setColor(token)}
              />
            )}
          </For>
        </Dropdown.Group>
        <Dropdown.Group>
          <Dropdown.GroupLabel>Highlight</Dropdown.GroupLabel>
          <ColorRow
            label="None"
            checked={highlight() === null}
            swatch={<Swatch class="border border-ink/30" />}
            onSelect={() => setHighlight(null)}
          />
          <For each={HIGHLIGHT_COLOR_TOKENS}>
            {(token) => (
              <ColorRow
                label={COLOR_LABELS[token]}
                checked={highlight() === token}
                swatch={<Swatch color={swatchHighlight(token)} />}
                onSelect={() => setHighlight(token)}
              />
            )}
          </For>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}

type AlignOption = {
  value: TextAlignment;
  label: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
  shortcut: ValidHotkey;
};

const ALIGN_OPTIONS: AlignOption[] = [
  { value: 'left', label: 'Left', icon: AlignLeft, shortcut: 'shift+cmd+l' },
  {
    value: 'center',
    label: 'Center',
    icon: AlignCenter,
    shortcut: 'shift+cmd+e',
  },
  { value: 'right', label: 'Right', icon: AlignRight, shortcut: 'shift+cmd+r' },
];

/**
 * The Align menu: left, center or right for every paragraph and heading the
 * selection touches. Disabled when it touches neither.
 */
export function AlignMenu(props: TextStyleMenuProps) {
  const alignment = () => props.state?.alignment ?? null;
  const current = () =>
    ALIGN_OPTIONS.find((option) => option.value === alignment()) ??
    ALIGN_OPTIONS[0];
  return (
    <Dropdown modal={false}>
      <Dropdown.Trigger
        variant="ghost"
        size="sm"
        aria-label="Align"
        tooltip={{
          content: `Align ${current().label.toLowerCase()}`,
          shortcut: current().shortcut,
        }}
        disabled={props.disabled || alignment() === null}
        class="gap-0.5 px-1.5"
      >
        <Dynamic component={current().icon} class="size-4 shrink-0" />
        <Show when={!props.compact}>
          <CaretDown class="size-3 shrink-0" />
        </Show>
      </Dropdown.Trigger>
      <Dropdown.Content
        class="max-h-(--kb-popper-content-available-height) overflow-y-auto"
        {...props.focus}
      >
        <Dropdown.Group>
          <For each={ALIGN_OPTIONS}>
            {(option) => (
              <Dropdown.Item
                class="h-8"
                role="menuitemradio"
                aria-checked={alignment() === option.value}
                onSelect={() =>
                  props.editor?.dispatchCommand(
                    SET_ALIGNMENT_COMMAND,
                    option.value
                  )
                }
              >
                <Dynamic component={option.icon} class="size-4 shrink-0" />
                <span class="flex-1 truncate">{option.label}</span>
                <Hotkey shortcut={option.shortcut} theme="subtle" />
                <SingleSelectCheck active={alignment() === option.value} />
              </Dropdown.Item>
            )}
          </For>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
