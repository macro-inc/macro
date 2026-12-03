import ListBullets from '@icon/system/regular/list-bullets.svg';
import ListNumbers from '@icon/system/regular/list-numbers.svg';
import PencilSimple from '@icon/system/regular/pencil-simple.svg';
import AlignCenter from '@icon/system/regular/text-align-center.svg';
import AlignLeft from '@icon/system/regular/text-align-left.svg';
import AlignRight from '@icon/system/regular/text-align-right.svg';
import Bold from '@icon/system/regular/text-b.svg';
import Italic from '@icon/system/regular/text-italic.svg';
import Underline from '@icon/system/regular/text-underline.svg';
import { Toolbar } from '@ui';
import { For, type JSX, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { TEXT_STYLES } from '../core/element-style';
import { InspectorSelect } from './inspector-select';

const ALIGNMENTS = [
  { value: 'left', label: 'Align left', icon: AlignLeft },
  { value: 'center', label: 'Align center', icon: AlignCenter },
  { value: 'right', label: 'Align right', icon: AlignRight },
] as const;

/** Text hosts that may hold only phrasing content, so no list. */
const INLINE_ONLY = new Set([
  'p',
  'h1',
  'h2',
  'h3',
  'h4',
  'h5',
  'h6',
  'span',
  'a',
  'em',
  'strong',
  'b',
  'i',
  'u',
  'small',
  'label',
  'button',
  'pre',
]);

/**
 * Pressing a button here must not take focus from the frame, where the person
 * may be typing: the frame would end the typing as it lost focus.
 */
const keepFocus = (event: MouseEvent) => event.preventDefault();

function FormatButton(props: {
  label: string;
  pressed?: boolean;
  onPress: () => void;
  children: JSX.Element;
}) {
  return (
    <Toolbar.Button
      aria-label={props.label}
      tooltip={props.label}
      aria-pressed={props.pressed}
      variant={props.pressed ? 'primary' : 'ghost'}
      onMouseDown={keepFocus}
      onClick={props.onPress}
    >
      {props.children}
    </Toolbar.Button>
  );
}

/**
 * The text toolbar over a picked text element. While the person types, the
 * buttons format what they selected; otherwise they style the whole element.
 */
export function TextFormatToolbar(props: {
  tag: string;
  typing: boolean;
  styles: Readonly<Record<string, string>>;
  onTextStyle: (tag: string) => void;
  /** A formatting command on the selected words, while typing. */
  onFormat: (command: string) => void;
  onStyle: (property: string, value: string | null) => void;
  onEditText: () => void;
}) {
  const bold = () => Number(props.styles['font-weight'] ?? 400) >= 600;
  const italic = () => props.styles['font-style'] === 'italic';
  const underline = () =>
    (props.styles['text-decoration-line'] ?? '').includes('underline');
  const styleOptions = () =>
    TEXT_STYLES.some((style) => style.value === props.tag)
      ? [...TEXT_STYLES]
      : [{ value: props.tag, label: 'Text' }, ...TEXT_STYLES];

  return (
    <Toolbar
      size="icon-sm"
      aria-label="Text formatting"
      class="pointer-events-auto shadow-lg"
      data-slides-text-toolbar
    >
      <Show when={!props.typing}>
        <div class="w-32" onMouseDown={(event) => event.stopPropagation()}>
          <InspectorSelect
            label="Text style"
            value={props.tag}
            options={styleOptions()}
            onChange={props.onTextStyle}
          />
        </div>
        <Toolbar.Divider />
      </Show>
      <Toolbar.Group>
        <FormatButton
          label="Bold"
          pressed={!props.typing && bold()}
          onPress={() =>
            props.typing
              ? props.onFormat('bold')
              : props.onStyle('font-weight', bold() ? '400' : '700')
          }
        >
          <Bold class="size-4" />
        </FormatButton>
        <FormatButton
          label="Italic"
          pressed={!props.typing && italic()}
          onPress={() =>
            props.typing
              ? props.onFormat('italic')
              : // Explicit: a tag or the deck's style can supply italics too.
                props.onStyle('font-style', italic() ? 'normal' : 'italic')
          }
        >
          <Italic class="size-4" />
        </FormatButton>
        <FormatButton
          label="Underline"
          pressed={!props.typing && underline()}
          onPress={() =>
            props.typing
              ? props.onFormat('underline')
              : props.onStyle(
                  'text-decoration',
                  underline() ? 'none' : 'underline'
                )
          }
        >
          <Underline class="size-4" />
        </FormatButton>
      </Toolbar.Group>
      <Toolbar.Divider />
      <Toolbar.Group>
        <For each={ALIGNMENTS}>
          {(alignment) => (
            <FormatButton
              label={alignment.label}
              pressed={props.styles['text-align'] === alignment.value}
              onPress={() => props.onStyle('text-align', alignment.value)}
            >
              <Dynamic component={alignment.icon} class="size-4" />
            </FormatButton>
          )}
        </For>
      </Toolbar.Group>
      <Toolbar.Divider />
      <Show
        when={props.typing}
        fallback={
          <FormatButton label="Edit text" onPress={props.onEditText}>
            <PencilSimple class="size-4" />
          </FormatButton>
        }
      >
        {/* A list inside a paragraph or heading is not valid HTML: written
            back, the parser would move it out, and the frame's elements
            would no longer match the source's. */}
        <Show when={!INLINE_ONLY.has(props.tag)}>
          <Toolbar.Group>
            <FormatButton
              label="Bulleted list"
              onPress={() => props.onFormat('insertUnorderedList')}
            >
              <ListBullets class="size-4" />
            </FormatButton>
            <FormatButton
              label="Numbered list"
              onPress={() => props.onFormat('insertOrderedList')}
            >
              <ListNumbers class="size-4" />
            </FormatButton>
          </Toolbar.Group>
        </Show>
      </Show>
    </Toolbar>
  );
}
