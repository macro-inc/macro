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
 * Starts a portaled root, such as a dialog, that paints outside every DOM
 * Layer. Without it the opener's Solid context survives the portal, so menus
 * inside would stack on whatever opened the root instead of taking the normal
 * menu fallback.
 */
export function LayerRoot(props: Pick<LayerProps, 'children'>) {
  return (
    <LayerContext.Provider value={undefined}>
      {props.children}
    </LayerContext.Provider>
  );
}

/** Float above the logical opener, retaining the normal menu fallback without a Layer. */
export function MenuLayer(props: Pick<LayerProps, 'children' | 'depth'>) {
  const parentDepth = useContext(LayerContext);
  return (
    <Layer
      depth={props.depth ?? (parentDepth ? undefined : 2)}
      offset={props.depth === undefined && parentDepth ? 1 : 0}
    >
      {props.children}
    </Layer>
  );
}
