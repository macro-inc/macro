import { type TextColors, textColorCssValue } from '@macro-inc/lexical-core';
import { cn } from '@ui';

/**
 * A letter drawn as text with these colors draws: in the text color, on the
 * background tint. No colors draws plain text.
 */
export function TextColorSwatch(props: { colors: TextColors; class?: string }) {
  const style = () => {
    const { text, background } = props.colors;
    return {
      color: text ? textColorCssValue('text', text) : undefined,
      'background-color': background
        ? textColorCssValue('background', background)
        : undefined,
    };
  };

  return (
    <span
      aria-hidden="true"
      class={cn(
        'inline-flex size-4 shrink-0 items-center justify-center rounded-xs border border-edge-muted text-[11px] leading-none font-semibold text-ink',
        props.class
      )}
      style={style()}
    >
      A
    </span>
  );
}
