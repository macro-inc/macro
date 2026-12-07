import { type Accessor, createContext, type JSX, useContext } from 'solid-js';

type LayerDepth = 0 | 1 | 2 | 3 | 4;

type LayerProps = {
  children?: JSX.Element;
  depth?: LayerDepth;
  offset?: number;
};

const LayerContext = createContext<Accessor<LayerDepth>>();

/** A `LayerRoot`'s depth, seen only until the first Layer inside it. */
const LayerRootContext = createContext<LayerDepth>();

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
      <LayerRootContext.Provider value={undefined}>
        <div data-layer data-depth={depth()} style={{ display: 'contents' }}>
          {props.children}
        </div>
      </LayerRootContext.Provider>
    </LayerContext.Provider>
  );
}

/**
 * Starts a portaled root, such as a dialog, at `depth`. Without it the
 * opener's Solid context survives the portal, so menus inside would stack on
 * whatever opened the root. The root's own chrome, a depthless Surface or
 * Panel directly inside it, takes the root's depth; Surfaces nested deeper
 * keep their usual default.
 */
export function LayerRoot(
  props: Pick<LayerProps, 'children'> & { depth: LayerDepth }
) {
  return (
    <LayerContext.Provider value={() => props.depth}>
      <LayerRootContext.Provider value={props.depth}>
        {props.children}
      </LayerRootContext.Provider>
    </LayerContext.Provider>
  );
}

/** The enclosing `LayerRoot`'s depth when no Layer sits in between. */
export function useLayerRootDepth() {
  return useContext(LayerRootContext);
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
