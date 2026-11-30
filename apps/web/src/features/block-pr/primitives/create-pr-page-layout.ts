import { createMediaQuery } from '@solid-primitives/media';
import { createElementSize } from '@solid-primitives/resize-observer';
import { type Accessor, createEffect, createSignal } from 'solid-js';

/** The page owns docking geometry while SidePanel.Root owns the saved preference. */
export function createPrPageLayout(
  changesVisible: Accessor<boolean>,
  sidePanel?: {
    isOpen: Accessor<boolean>;
    setIsOverlayMode: (overlay: boolean) => void;
  }
) {
  const [root, setRoot] = createSignal<HTMLDivElement>();
  const size = createElementSize(root);
  const width = () => size.width ?? 0;
  const floatingDetails = () => width() < 1224 || changesVisible();
  const dockedDetails = () =>
    !floatingDetails() && Boolean(sidePanel?.isOpen());
  const reducedMotion =
    typeof window.matchMedia === 'function'
      ? createMediaQuery('(prefers-reduced-motion: reduce)')
      : () => false;
  const [dockedPresent, setDockedPresent] = createSignal(dockedDetails());
  // Root starts in closed overlay mode until its layout reports actual geometry.
  createEffect(() => sidePanel?.setIsOverlayMode(floatingDetails()));
  // Reserve the dock's space through the exit slide, then release it in one step.
  createEffect(() => {
    if (dockedDetails()) setDockedPresent(true);
    else if (floatingDetails() || reducedMotion()) setDockedPresent(false);
  });
  return {
    setRoot,
    width,
    floatingDetails,
    dockedDetails,
    dockedPresent,
    finishDockedExit: () => {
      if (!dockedDetails()) setDockedPresent(false);
    },
  };
}
