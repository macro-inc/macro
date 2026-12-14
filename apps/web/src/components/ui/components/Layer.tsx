import { type Accessor, createContext, type JSX, useContext } from 'solid-js';

type LayerDepth = 0 | 1 | 2 | 3 | 4;

type LayerProps = {
  children?: JSX.Element;
  depth?: LayerDepth;
  offset?: number;
};

const LayerContext = createContext<Accessor<LayerDepth>>();

function clampDepth(depth: number): LayerDepth {
  return Math.min(4, Math.max(0, depth)) as LayerDepth;
}

/** Marks a subtree with an absolute or parent-relative surface depth. */
export function Layer(props: LayerProps) {
  const parentDepth = useContext(LayerContext);
  const depth = () =>
    clampDepth((props.depth ?? parentDepth?.() ?? 0) + (props.offset ?? 0));

  return (
    <LayerContext.Provider value={depth}>
      <div data-layer data-depth={depth()} style={{ display: 'contents' }}>
        {props.children}
      </div>
    </LayerContext.Provider>
  );
}

/**
 * Sets the Layer depth that nested layers (menus, popovers, hover cards,
 * nested Layers) measure from, without adding the data-depth marker, so
 * nothing inside changes colour. For a host whose Layer depth doesn't match
 * what it paints; a host that should also repaint (the calendar composer)
 * pins a `Layer` instead.
 */
export function LayerScope(props: {
  children?: JSX.Element;
  depth: LayerDepth;
}) {
  return (
    <LayerContext.Provider value={() => props.depth}>
      {props.children}
    </LayerContext.Provider>
  );
}

/**
 * Float above the logical opener, retaining the normal menu fallback without a
 * Layer. `extraOffset` stands a menu that many levels deeper than usual (a
 * menu that opens from a menu and should stand out from it); depth still
 * clamps at 4.
 */
export function MenuLayer(
  props: Pick<LayerProps, 'children' | 'depth'> & { extraOffset?: number }
) {
  const parentDepth = useContext(LayerContext);
  return (
    <Layer
      depth={props.depth ?? (parentDepth ? undefined : 2)}
      offset={
        (props.depth === undefined && parentDepth ? 1 : 0) +
        (props.extraOffset ?? 0)
      }
    >
      {props.children}
    </Layer>
  );
}
