import ArrowBendUpLeftIcon from '@icon/system/regular/arrow-bend-up-left.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import FileTextIcon from '@icon/system/regular/file-text.svg';
import PaperPlaneIcon from '@icon/system/regular/paper-plane-tilt.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { cn } from '@ui';
import {
  type Component,
  type ComponentProps,
  type JSX,
  splitProps,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import { AppearanceGlyph } from '../../entity-appearance/components/appearance-glyph';
import { appearanceColor } from '../../entity-appearance/core/appearance';
import type { Suggestion } from '../core/suggestion';

type Look = {
  icon: Component<{ class?: string }>;
  /** The glyph's colour. */
  tint: string;
};

/**
 * Each kind's glyph in its own colour, from the tints the routine cards give
 * the parts of the app, so the kinds can be told apart at a glance.
 */
function suggestionLook(suggestion: Suggestion): Look {
  return match(suggestion)
    .returnType<Look>()
    .with({ kind: 'prompt', runMode: 'composer' }, () => ({
      icon: SparkleIcon,
      tint: 'text-purple',
    }))
    .with({ kind: 'prompt', runMode: 'background' }, (prompt) =>
      prompt.sends
        ? { icon: PaperPlaneIcon, tint: 'text-yellow' }
        : { icon: SparkleIcon, tint: 'text-accent' }
    )
    .with({ kind: 'entity', action: 'reply' }, () => ({
      icon: EnvelopeIcon,
      tint: 'text-blue',
    }))
    .with({ kind: 'entity', action: 'review' }, () => ({
      icon: FileTextIcon,
      tint: 'text-cyan',
    }))
    .with({ kind: 'entity', action: 'follow_up' }, () => ({
      icon: ArrowBendUpLeftIcon,
      tint: 'text-green',
    }))
    .with({ kind: 'routine' }, () => ({
      icon: ClockIcon,
      tint: 'text-orange',
    }))
    .exhaustive();
}

/**
 * A suggestion's glyph: the icon its generation picked, else its kind's. It
 * takes the surrounding ink.
 */
export function SuggestionGlyph(props: {
  suggestion: Suggestion;
  class?: string;
}) {
  return (
    <span
      aria-hidden="true"
      class={cn('flex shrink-0 items-center justify-center', props.class)}
      // An emoji is sized against the glyph's width.
      style={{ 'container-type': 'inline-size' }}
    >
      <AppearanceGlyph appearance={props.suggestion.appearance}>
        <Dynamic
          component={suggestionLook(props.suggestion).icon}
          class="size-full"
        />
      </AppearanceGlyph>
    </span>
  );
}

/**
 * A suggestion's colour as an inline style: the one its generation picked,
 * else none, and its kind's tint class colours it.
 */
function suggestionColor(suggestion: Suggestion): string | undefined {
  return appearanceColor(suggestion.appearance?.color);
}

/**
 * A suggestion's own colour for what it wraps: the one its generation picked,
 * else its kind's. Grey once the suggestion is put aside.
 */
export function SuggestionTint(
  props: { suggestion: Suggestion; muted?: boolean } & ComponentProps<'span'>
) {
  const [local, rest] = splitProps(props, ['suggestion', 'muted', 'class']);
  const color = () =>
    local.muted ? undefined : suggestionColor(local.suggestion);

  return (
    <span
      {...rest}
      class={cn(
        'flex shrink-0 items-center justify-center',
        local.muted && 'text-ink-placeholder',
        !local.muted && !color() && suggestionLook(local.suggestion).tint,
        local.class
      )}
      style={color() ? { color: color() } : undefined}
    />
  );
}

/**
 * A suggestion's tile: a square washed with its colour, which tells one row
 * from the next at a glance. It holds the suggestion's glyph unless given
 * something else to hold.
 */
export function SuggestionTile(props: {
  suggestion: Suggestion;
  muted?: boolean;
  children?: JSX.Element;
}) {
  return (
    <SuggestionTint
      suggestion={props.suggestion}
      muted={props.muted}
      class="size-8 rounded-lg bg-current/15"
      data-suggestion-tile
    >
      {props.children ?? (
        <SuggestionGlyph suggestion={props.suggestion} class="size-4" />
      )}
    </SuggestionTint>
  );
}
