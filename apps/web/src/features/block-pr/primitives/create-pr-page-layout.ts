import { createMediaQuery } from '@solid-primitives/media';
import { createElementSize } from '@solid-primitives/resize-observer';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
} from 'solid-js';

type PrDetailsMotion = {
  changes: boolean;
  floating: boolean;
  overlay: boolean;
  open: boolean;
  animate: boolean;
};

/** The page owns docking geometry while SidePanel.Root owns the saved preference. */
export function createPrPageLayout(
  changesVisible: Accessor<boolean>,
  sidePanel?: {
    isOpen: Accessor<boolean>;
    isOverlayMode?: Accessor<boolean>;
    setIsOverlayMode: (overlay: boolean) => void;
  }
) {
  const [root, setRoot] = createSignal<HTMLDivElement>();
  const size = createElementSize(root);
  const width = () => size.width ?? 0;
  const floatingDetails = createMemo(() => width() < 1224 || changesVisible());
  const dockedDetails = () =>
    !floatingDetails() && Boolean(sidePanel?.isOpen());
  // Mode changes also switch SidePanel's saved/overlay state. Only an open-state
  // change within the same settled mode represents a user toggle, including hotkeys.
  const motion = createMemo<PrDetailsMotion>((previous) => {
    const floating = floatingDetails();
    const overlay = sidePanel?.isOverlayMode?.() ?? floating;
    const changes = changesVisible();
    const open = Boolean(sidePanel?.isOpen());
    let animate = false;
    if (
      previous &&
      previous.changes === changes &&
      previous.floating === floating &&
      previous.overlay === overlay &&
      overlay === floating
    ) {
      animate = previous.animate || previous.open !== open;
    }
    return { changes, floating, overlay, open, animate };
  });
  const reducedMotion =
    typeof window.matchMedia === 'function'
      ? createMediaQuery('(prefers-reduced-motion: reduce)')
      : () => false;
  const animateDetails = () => motion().animate && !reducedMotion();
  const [dockedPresent, setDockedPresent] = createSignal(dockedDetails());
  // Root starts in closed overlay mode until its layout reports actual geometry.
  createEffect(() => sidePanel?.setIsOverlayMode(floatingDetails()));
  // Reserve the dock's space through the exit slide, then release it in one step.
  createEffect(() => {
    if (dockedDetails()) setDockedPresent(true);
    else if (floatingDetails() || !animateDetails()) setDockedPresent(false);
  });
  return {
    setRoot,
    width,
    floatingDetails,
    dockedDetails,
    dockedPresent,
    animateDetails,
    finishDockedExit: () => {
      if (!dockedDetails()) setDockedPresent(false);
    },
  };
}
