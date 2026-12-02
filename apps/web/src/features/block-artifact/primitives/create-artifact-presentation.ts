import { beginInteraction } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { type Accessor, createSignal, onCleanup } from 'solid-js';

/** Presenting an artifact's page: Macro's frame around it, full screen. */
export type ArtifactPresentation = {
  /** Whether the browser lets the page go full screen here. */
  available: Accessor<boolean>;
  /** Whether the page fills the screen now. */
  presenting: Accessor<boolean>;
  /** Present the page. Call from the person's click or key press. */
  present: () => void;
  /** The element that goes full screen: the frame, without Macro's chrome. */
  attach: (element: HTMLElement) => void;
};

/**
 * Full screen for one artifact surface. Only Macro's chrome enters it, from
 * the person's gesture; the page can't, since its frames allow no full
 * screen. The browser's own Esc leaves it. Only the desktop header offers
 * it.
 */
export function createArtifactPresentation(
  documentId: Accessor<string>
): ArtifactPresentation {
  const [element, setElement] = createSignal<HTMLElement>();
  const [presenting, setPresenting] = createSignal(false);

  // The browser leaves full screen on its own (Esc, or the element leaving
  // the document), so presenting follows its events.
  const sync = () => {
    const current = element();
    setPresenting(
      current !== undefined && document.fullscreenElement === current
    );
  };
  document.addEventListener('fullscreenchange', sync);
  onCleanup(() => {
    document.removeEventListener('fullscreenchange', sync);
    if (presenting() && document.fullscreenElement) {
      fireAndForget(document.exitFullscreen(), 'artifact-presentation');
    }
  });

  const available = () =>
    document.fullscreenEnabled === true && element() !== undefined;

  const enter = async (target: HTMLElement) => {
    const interaction = beginInteraction('artifact.present', {
      attributes: { 'artifact.document_id': documentId() },
    });
    try {
      await target.requestFullscreen();
      interaction.span.setAttr('artifact.presented', true);
      // The page takes the person's keys at once (its own slides step with
      // the arrows); the frame document passes focus on to it.
      target.querySelector('iframe')?.focus();
    } catch {
      // The browser refused: no gesture, or full screen is blocked here.
      interaction.span.setAttr('artifact.presented', false);
    } finally {
      interaction.end();
    }
  };

  return {
    available,
    presenting,
    present() {
      const target = element();
      if (!target || !available() || presenting()) return;
      fireAndForget(enter(target), 'artifact-presentation');
    },
    attach: setElement,
  };
}
