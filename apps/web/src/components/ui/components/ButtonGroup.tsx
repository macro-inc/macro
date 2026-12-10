import {
  type ComponentProps,
  createContext,
  type JSX,
  splitProps,
  useContext,
  type ValidComponent,
} from 'solid-js';
import { cn } from '../utils/classname';
import { buttonControlFrames } from '../utils/control-sizes';
import {
  Button,
  type ButtonFinish,
  type ButtonProps,
  type ButtonSize,
  type ButtonVariant,
  buttonFrameClasses,
} from './Button';

type ButtonGroupOrientation = 'horizontal' | 'vertical';
type ButtonGroupContextValue = {
  variant: ButtonVariant;
  size: ButtonSize;
  orientation: ButtonGroupOrientation;
};

const ButtonGroupContext = createContext<ButtonGroupContextValue>();
export const useButtonGroupContext = () => useContext(ButtonGroupContext);

/**
 * Ends the group for its children. Context follows the component tree through
 * a portal, so a panel opened from a segment would otherwise frame its inputs
 * as segments of that group.
 */
export function ButtonGroupBoundary(props: { children: JSX.Element }) {
  return (
    <ButtonGroupContext.Provider value={undefined}>
      {props.children}
    </ButtonGroupContext.Provider>
  );
}

export type ButtonGroupProps = Omit<ComponentProps<'div'>, 'size'> & {
  /** Softer secondary frame by default; primary is solid neutral and accent is explicit. */
  variant?: ButtonVariant;
  /** The shared frame adapts by default; segments always stay flat. */
  /** Groups are header frames; the chrome `island` finish is for one Button. */
  finish?: Exclude<ButtonFinish, 'island'>;
  size?: ButtonSize;
  orientation?: ButtonGroupOrientation;
};

/** Layout only; Button owns the frame's colors, border, and optional finish. */
export const buttonGroupVariants =
  'inline-flex items-stretch justify-center rounded-full border data-[orientation=horizontal]:flex-row data-[orientation=vertical]:flex-col has-[[data-slot=input-group-control]:focus-visible]:ring-2 has-[[data-slot=input-group-control]:focus-visible]:ring-button-focus';
export const buttonGroupDividerVariants =
  'shrink-0 self-stretch bg-divider data-[orientation=horizontal]:w-px data-[orientation=vertical]:h-px';

export function ButtonGroup(props: ButtonGroupProps) {
  const [local, rest] = splitProps(props, [
    'variant',
    'finish',
    'size',
    'orientation',
    'class',
    'children',
  ]);
  const variant = () => local.variant ?? 'secondary';
  const size = () => local.size ?? 'md';
  const orientation = () => local.orientation ?? 'horizontal';
  const context: ButtonGroupContextValue = {
    get variant() {
      return variant();
    },
    get size() {
      return size();
    },
    get orientation() {
      return orientation();
    },
  };

  return (
    <ButtonGroupContext.Provider value={context}>
      <div
        {...rest}
        data-slot="button-group"
        data-orientation={orientation()}
        data-size={size()}
        data-variant={variant()}
        data-finish={local.finish}
        class={cn(
          buttonGroupVariants,
          orientation() === 'horizontal' && buttonControlFrames[size()],
          orientation() === 'horizontal' && 'touch:min-h-9',
          buttonFrameClasses({ variant: variant(), finish: local.finish }),
          local.class
        )}
        role="group"
      >
        {/* Outer segments inherit the group's radius so inset focus outlines follow
            rounded ends; forward only each wrapper div's own outer ends. */}
        <div
          class={cn(
            'flex min-w-0 flex-1 items-stretch justify-center overflow-hidden rounded-[inherit] [flex-direction:inherit]',
            orientation() === 'horizontal'
              ? '[&>div:not([role=separator],[data-slot=input-group]):nth-child(1_of_:not([hidden],.hidden))]:rounded-l-[inherit] [&>div:not([role=separator],[data-slot=input-group]):nth-last-child(1_of_:not([hidden],.hidden))]:rounded-r-[inherit]'
              : '[&>div:not([role=separator],[data-slot=input-group]):nth-child(1_of_:not([hidden],.hidden))]:rounded-t-[inherit] [&>div:not([role=separator],[data-slot=input-group]):nth-last-child(1_of_:not([hidden],.hidden))]:rounded-b-[inherit]'
          )}
        >
          {local.children}
        </div>
      </div>
    </ButtonGroupContext.Provider>
  );
}

/** Only explicit segments inherit the group; ordinary Buttons remain independent. */
function GroupButton<T extends ValidComponent = 'button'>(
  props: ButtonProps<T>
) {
  const group = useButtonGroupContext();
  const [local, rest] = splitProps(props as ButtonProps, [
    'variant',
    'finish',
    'size',
    'class',
  ]);
  const variant = () => local.variant ?? group?.variant ?? 'primary';

  return (
    <Button
      {...rest}
      data-button-group-button=""
      variant={variant()}
      size={local.size ?? group?.size}
      finish={group ? 'flat' : local.finish}
      class={cn(
        group && 'self-stretch rounded-none border-0 shadow-none',
        // Ignore hidden tooltip/dropdown markers when picking the outer segments.
        group?.orientation === 'horizontal' &&
          'h-auto touch:min-h-0 [&:nth-child(1_of_:not([hidden],.hidden))]:rounded-l-[inherit] [&:nth-last-child(1_of_:not([hidden],.hidden))]:rounded-r-[inherit]',
        group && variant() === group.variant && 'bg-transparent',
        group?.orientation === 'vertical' &&
          'w-full [&:nth-child(1_of_:not([hidden],.hidden))]:rounded-t-[inherit] [&:nth-last-child(1_of_:not([hidden],.hidden))]:rounded-b-[inherit]',
        local.class
      )}
    />
  );
}

function Divider(props: { class?: string }) {
  const group = useButtonGroupContext();
  const orientation = () => group?.orientation ?? 'horizontal';
  return (
    <div
      role="separator"
      aria-orientation={orientation()}
      data-orientation={orientation()}
      class={cn(buttonGroupDividerVariants, props.class)}
    />
  );
}

ButtonGroup.Button = GroupButton;
ButtonGroup.Divider = Divider;
