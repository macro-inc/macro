import { isInBlock } from '@core/block';
import { blockElementSignal } from '@core/signal/blockElement';
import {
  autoUpdate,
  type Boundary,
  computePosition,
  detectOverflow,
  flip,
  hide,
  type Middleware,
  offset as offsetMiddleware,
  type Placement,
  shift,
} from '@floating-ui/dom';
import { mergeRefs } from '@solid-primitives/refs';
import { cn, Layer } from '@ui';
import {
  createEffect,
  createSignal,
  type JSX,
  onCleanup,
  type Ref,
} from 'solid-js';

type PopupPositionerProps = {
  /** Reference element the popup is positioned against. */
  anchor: HTMLElement;
  children: JSX.Element;
  /** Preferred placement relative to the anchor. Defaults to `bottom`. */
  placement?: Placement;
  /** Gap between the anchor and the popup, in pixels. Defaults to 12. */
  offset?: number;
  /** Padding kept between the popup and the boundary when shifting. Defaults to 8. */
  shiftPadding?: number;
  /**
   * Clip the popup to the surrounding block element rather than the default
   * clipping ancestors. Only takes effect inside a block context.
   */
  useBlockBoundary?: boolean;
  /**
   * Element the popup is kept inside horizontally (with `shiftPadding`), such
   * as the editor's text column. Overrides `useBlockBoundary` for shifting.
   */
  shiftBoundary?: Element;
  /**
   * For a `top` placement: move below the anchor only when less than this
   * many pixels are visible above it, instead of whenever the popup would
   * overflow.
   */
  minSpaceAbove?: number;
  /**
   * Hide the popup while its anchor is scrolled out of the clipping area,
   * instead of pinning it to the area's edge.
   */
  hideWhenAnchorHidden?: boolean;
  /** Stacking depth for the floating layer. Defaults to 2. */
  layerDepth?: 0 | 1 | 2 | 3 | 4;
  /** Classes on the positioned container, including its stacking order. */
  class?: string;
  /** Forwarded to the positioned container element. */
  ref?: Ref<HTMLDivElement>;
};

/**
 * Keeps a `top` placement while at least `minSpace` pixels of the clipping
 * area are visible above the anchor, and moves the popup below it otherwise.
 */
function stayAboveUnlessCramped(minSpace: number): Middleware {
  return {
    name: 'stayAboveUnlessCramped',
    async fn(state) {
      const [side, alignment] = state.placement.split('-');
      if (side !== 'top') return {};
      const overflow = await detectOverflow(state, {
        elementContext: 'reference',
      });
      // `overflow.top` is how far the anchor's top sits above the clip edge.
      if (-overflow.top >= minSpace) return {};
      const placement = (
        alignment ? `bottom-${alignment}` : 'bottom'
      ) as Placement;
      return { reset: { placement } };
    },
  };
}

/**
 * Headless positioning wrapper. Anchors its children to a reference element
 * using floating-ui and keeps them positioned on scroll/resize. It renders no
 * visual chrome of its own — wrap the children in `Toolbar` (or any other
 * component) for styling.
 */
export function PopupPositioner(props: PopupPositionerProps) {
  const [popupRef, setPopupRef] = createSignal<HTMLDivElement>();
  const [position, setPosition] = createSignal({ x: 0, y: 0 });
  const [anchorHidden, setAnchorHidden] = createSignal(false);

  let boundary: Boundary = 'clippingAncestors';
  if (props.useBlockBoundary && isInBlock()) {
    const blockEl = blockElementSignal.get;
    boundary = blockEl() ?? 'clippingAncestors';
  }

  const updatePosition = async () => {
    const ref = popupRef();
    if (!ref) return;
    const minSpaceAbove = props.minSpaceAbove;
    const { x, y, middlewareData } = await computePosition(props.anchor, ref, {
      placement: props.placement ?? 'bottom',
      middleware: [
        offsetMiddleware(props.offset ?? 12),
        minSpaceAbove === undefined
          ? flip({
              fallbackStrategy: 'initialPlacement',
              boundary,
            })
          : stayAboveUnlessCramped(minSpaceAbove),
        shift({
          padding: props.shiftPadding ?? 8,
          boundary: props.shiftBoundary ?? boundary,
        }),
        ...(props.hideWhenAnchorHidden
          ? [hide({ strategy: 'referenceHidden' })]
          : []),
      ],
    });

    setPosition({ x, y });
    setAnchorHidden(middlewareData.hide?.referenceHidden ?? false);
  };

  createEffect(() => {
    const ref = popupRef();
    if (!ref) return;

    const cleanup = autoUpdate(props.anchor, ref, updatePosition);
    onCleanup(() => cleanup());
  });

  return (
    <Layer depth={props.layerDepth ?? 2}>
      <div
        ref={mergeRefs(setPopupRef, props.ref)}
        class={cn('absolute', props.class)}
        style={{
          left: `${position().x}px`,
          top: `${position().y}px`,
          'transform-origin': 'top',
          visibility: anchorHidden() ? 'hidden' : undefined,
        }}
      >
        {props.children}
      </div>
    </Layer>
  );
}
