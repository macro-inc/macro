import { type JSX, splitProps } from 'solid-js';
import { cn } from '../utils/classname';
import { Layer, MenuLayer, useLayerRootDepth } from './Layer';

export type SurfaceProps = Omit<JSX.HTMLAttributes<HTMLDivElement>, 'style'> & {
  depth?: 0 | 1 | 2 | 3 | 4;
  style?: JSX.CSSProperties;
  edgeColor?: string;
  highlightColor?: string;
  active?: boolean;
  solid?: boolean;
  hideBorder?: boolean;
};

function SurfaceContent(props: SurfaceProps) {
  const [local, rest] = splitProps(props, [
    'highlightColor',
    'edgeColor',
    'children',
    'active',
    'solid',
    'depth',
    'class',
    'style',
    'hideBorder',
  ]);

  const style = (): JSX.CSSProperties => {
    const base: JSX.CSSProperties = {};

    if (!local.hideBorder) {
      base.border = `var(--app-border-width, 0.5px) solid ${local.edgeColor ?? 'var(--color-edge)'}`;
    }

    if (local.active) {
      const ring = local.highlightColor ?? 'var(--color-edge)';
      base['box-shadow'] =
        `0 0 0 2px color-mix(in srgb, ${ring} 60%, transparent)`;
    }

    return { ...base, ...local.style };
  };

  return (
    <div
      style={style()}
      class={cn(
        'relative rounded-md overflow-clip min-h-0 size-full bg-surface',
        local.class
      )}
      {...rest}
      data-surface
    >
      {local.children}
    </div>
  );
}

export function Surface(props: SurfaceProps) {
  const rootDepth = useLayerRootDepth();
  return (
    <Layer depth={props.depth ?? rootDepth ?? 0}>
      <SurfaceContent {...props} />
    </Layer>
  );
}

/** Surface chrome at the menu's parent-relative depth. */
export function MenuSurface(props: SurfaceProps) {
  return (
    <MenuLayer depth={props.depth}>
      <SurfaceContent {...props} />
    </MenuLayer>
  );
}
