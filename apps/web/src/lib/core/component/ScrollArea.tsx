import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { mergeRefs } from '@solid-primitives/refs';
import { cn } from '@ui/utils/classname';
import {
  createContext,
  createSignal,
  type JSX,
  splitProps,
  useContext,
  type ValidComponent,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { CustomScrollbar } from './CustomScrollbar';

const ScrollAreaContext = createContext<{
  viewport: () => HTMLDivElement | undefined;
  setViewport: (element: HTMLDivElement) => void;
}>();

function useScrollArea() {
  const context = useContext(ScrollAreaContext);
  if (!context) throw new Error('ScrollArea parts require ScrollArea.Root');
  return context;
}

function Root(props: JSX.HTMLAttributes<HTMLDivElement>) {
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  const [local, rest] = splitProps(props, ['class', 'children']);
  return (
    <ScrollAreaContext.Provider value={{ viewport, setViewport }}>
      <div
        class={cn('relative flex min-h-0 min-w-0 flex-col', local.class)}
        {...rest}
      >
        {local.children}
      </div>
    </ScrollAreaContext.Provider>
  );
}

/** The original native scroll owner; refs, events, data attributes and sticky children stay here. */
function Viewport(
  props: JSX.HTMLAttributes<HTMLDivElement> & { as?: ValidComponent }
) {
  const context = useScrollArea();
  const [local, rest] = splitProps(props, ['as', 'class', 'ref']);
  return (
    <Dynamic
      component={local.as ?? 'div'}
      ref={mergeRefs(context.setViewport, local.ref)}
      class={cn(
        'min-h-0 min-w-0 flex-1 overflow-y-auto not-touch:scrollbar-hidden',
        local.class
      )}
      {...rest}
    />
  );
}

function Scrollbar(props: {
  class?: string;
  horizontal?: boolean;
  insets?: { start: number; end: number };
  onScrollIntent?: (delta: number) => void;
}) {
  const context = useScrollArea();
  return (
    <CustomScrollbar
      {...props}
      enabled={!isTouchDevice()}
      scrollContainer={context.viewport}
      watchContent
    />
  );
}

/** Native scrolling with the app's existing overlay scrollbar, without changing content geometry. */
export const ScrollArea = { Root, Viewport, Scrollbar };
