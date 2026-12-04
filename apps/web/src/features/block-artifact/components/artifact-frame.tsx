import { FRAME_SANDBOX } from '../core/frame-message';

/**
 * Macro's frame document for an artifact, which holds the page. The sandbox
 * gives it scripts on its own origin and nothing else: no popups, forms,
 * modals, downloads or navigation of the app.
 */
export function ArtifactFrame(props: {
  src: string;
  title: string;
  onLoad: (frame: Window | null) => void;
}) {
  let iframe: HTMLIFrameElement | undefined;
  return (
    <iframe
      ref={iframe}
      src={props.src}
      title={props.title}
      sandbox={FRAME_SANDBOX}
      referrerPolicy="no-referrer"
      allow=""
      class="block size-full border-0 bg-surface"
      onLoad={() => props.onLoad(iframe?.contentWindow ?? null)}
    />
  );
}
