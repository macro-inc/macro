import {
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { useArtifactLibrary } from '../context/artifact-library';
import {
  ARTIFACT_SANDBOX,
  artifactThemeTokens,
  composeArtifactDocument,
  isArtifactEditMessage,
  isArtifactLoadMarker,
} from '../core/artifact-document';

interface FrameLoad {
  content: string;
  generation: number;
  reload: number | undefined;
}

/**
 * Runs artifact HTML in an opaque-origin frame, laid out at its design size and
 * scaled to fit. Never add `allow-same-origin`: with `allow-scripts` the document
 * could remove its own sandbox and act as the signed-in user.
 */
export function ArtifactFrame(props: {
  html: string;
  title: string;
  designWidth: number;
  designHeight: number;
  interactive: boolean;
  /** Mount even offscreen, for renders that must capture every artifact. */
  eager?: boolean;
  /** A navigation key pressed while focus is inside the frame. */
  onKey?: (key: string) => void;
  /** Show the finished look: no arrival animation, every fragment revealed. */
  still?: boolean;
  /** How many of a slide's fragments are revealed. */
  step?: number;
  /**
   * The frame made this change of `html` itself and already shows it, so it
   * keeps running instead of loading again.
   */
  inPlace?: boolean;
  /** Load again when this changes, dropping what the frame changed itself. */
  reload?: number;
  /** Let the person pick and retype elements; what they do arrives in `onEdit`. */
  editing?: boolean;
  /** A message from the editing script. It reports; the host decides. */
  onEdit?: (message: Record<string, unknown>) => void;
  /** How the host sends the editing script a command. */
  onCommands?: (send: (command: Record<string, unknown>) => void) => void;
}) {
  let host!: HTMLDivElement;
  let frame: HTMLIFrameElement | undefined;
  const artifacts = useArtifactLibrary();
  const [size, setSize] = createSignal({ width: 0, height: 0 });
  const [visible, setVisible] = createSignal(!!props.eager);
  const [generation, setGeneration] = createSignal(0);
  const [navigatedAway, setNavigatedAway] = createSignal(false);
  let restarts: number[] = [];

  const scale = () =>
    Math.min(
      size().width / props.designWidth,
      size().height / props.designHeight
    );
  const loadToken = crypto.randomUUID();
  const editToken = crypto.randomUUID();
  // Composed only while on screen: a canvas can hold hundreds of artifacts.
  const srcdoc = createMemo(() =>
    visible()
      ? composeArtifactDocument(
          props.html,
          artifactThemeTokens(document.documentElement),
          artifacts.library(),
          loadToken,
          {
            component: artifacts.component,
            images: artifacts.images,
            still: props.still,
            editToken: props.editing ? editToken : undefined,
          }
        )
      : undefined
  );
  // The source the current load shows, with the changes it made itself.
  let showing: string | undefined;
  // A new load reloads the frame.
  const mounted = createMemo<FrameLoad | undefined>((previous) => {
    const content = srcdoc();
    if (content === undefined) return undefined;
    const load = { content, generation: generation(), reload: props.reload };
    const html = props.html;
    const keep =
      !!props.inPlace &&
      html !== showing &&
      previous?.generation === load.generation &&
      previous.reload === load.reload;
    showing = html;
    return keep ? previous : load;
  });
  createEffect(
    on(srcdoc, () => {
      restarts = [];
      setNavigatedAway(false);
    })
  );

  /**
   * The policy cannot follow a navigation to another page, so a load that was not
   * announced with this frame's token replaces the frame with the artifact's
   * own document. Moving a frame in the DOM, which a layer reorder does, reloads it
   * and announces again, so it needs no restart. An artifact that keeps leaving is
   * stopped.
   */
  const restart = () => {
    const now = Date.now();
    restarts = [...restarts.filter((at) => now - at < 10_000), now];
    if (restarts.length > 3) setNavigatedAway(true);
    else setGeneration((value) => value + 1);
  };

  // The frame's origin is opaque, so there is no origin to address it by.
  const sendStep = () => {
    if (props.step === undefined) return;
    frame?.contentWindow?.postMessage({ macroSlideStep: props.step }, '*');
  };
  createEffect(on(() => props.step, sendStep, { defer: true }));
  props.onCommands?.((command) =>
    frame?.contentWindow?.postMessage({ macroEditCommand: command }, '*')
  );

  onMount(() => {
    // Everything the frame says is a request the host may ignore, never data it trusts.
    const onFrameMessage = (event: MessageEvent) => {
      if (!frame || event.source !== frame.contentWindow) return;

      const data: unknown = event.data;
      if (!data || typeof data !== 'object') return;

      if (isArtifactEditMessage(data, editToken)) {
        if (props.editing) props.onEdit?.(data);
        return;
      }

      if (
        'macroArtifactKey' in data &&
        typeof data.macroArtifactKey === 'string'
      )
        props.onKey?.(data.macroArtifactKey);

      // A slide has loaded: show it at the step the host is on.
      if ('macroSlideFragments' in data) sendStep();
    };
    window.addEventListener('message', onFrameMessage);
    onCleanup(() => window.removeEventListener('message', onFrameMessage));

    const sizes = new ResizeObserver(([entry]) => {
      if (!entry) return;
      setSize({
        width: entry.contentRect.width,
        height: entry.contentRect.height,
      });
    });
    sizes.observe(host);
    onCleanup(() => sizes.disconnect());

    if (props.eager) return;
    // A canvas can hold many artifacts; only those on screen run their scripts.
    const viewport = new IntersectionObserver(([entry]) => {
      setVisible(!!entry?.isIntersecting);
    });
    viewport.observe(host);
    onCleanup(() => viewport.disconnect());
  });

  return (
    <div ref={host} class="relative size-full overflow-hidden">
      <Show
        when={!navigatedAway()}
        fallback={
          <div class="grid size-full place-items-center p-4 text-center text-xs text-ink-muted">
            This artifact tried to leave its page and was stopped.
          </div>
        }
      >
        <Show when={mounted()} keyed>
          {(mount) => {
            let element: HTMLIFrameElement | undefined;
            let loads = 0;
            let announced = 0;
            let checkLoad: ReturnType<typeof setTimeout> | undefined;
            const onMessage = (event: MessageEvent) => {
              if (
                element &&
                event.source === element.contentWindow &&
                isArtifactLoadMarker(event.data, loadToken)
              )
                announced += 1;
            };
            window.addEventListener('message', onMessage);
            onCleanup(() => {
              window.removeEventListener('message', onMessage);
              clearTimeout(checkLoad);
            });

            return (
              <iframe
                title={props.title}
                data-canvas-artifact-frame
                sandbox={ARTIFACT_SANDBOX}
                allow=""
                referrerPolicy="no-referrer"
                srcdoc={mount.content}
                tabIndex={props.interactive ? 0 : -1}
                ref={(iframe) => {
                  element = iframe;
                  frame = iframe;
                }}
                onLoad={() => {
                  // The message and the load event can arrive in either order.
                  loads += 1;
                  clearTimeout(checkLoad);
                  checkLoad = setTimeout(() => {
                    if (loads > announced) restart();
                  }, 250);
                }}
                class="absolute left-1/2 top-1/2 border-0"
                style={{
                  width: `${props.designWidth}px`,
                  height: `${props.designHeight}px`,
                  transform: `translate(-50%, -50%) scale(${scale()})`,
                  'pointer-events': props.interactive ? 'auto' : 'none',
                }}
              />
            );
          }}
        </Show>
      </Show>
    </div>
  );
}
