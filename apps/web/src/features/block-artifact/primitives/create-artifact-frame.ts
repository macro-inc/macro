import { fireAndForget } from '@core/util/fireAndForget';
import type { ArtifactViewResponse } from '@service-storage/generated/schemas/artifactViewResponse';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import {
  type FrameTheme,
  type FrameThemeTokens,
  frameOrigin,
  focusMessage,
  frameSrc,
  type PageMessage,
  readFrameMessage,
  relayMessage,
  renewalDelayMs,
  themeMessage,
  tokenMessage,
} from '../core/frame-message';

const NO_TOKENS: FrameThemeTokens = Object.freeze({});

export type ArtifactViewFetcher = (
  documentId: string,
  version: number | undefined,
  scene: string | undefined
) => Promise<ArtifactViewResponse>;

/** The frame document a version opens in, fixed until the version or scene changes. */
type FrameTarget = { frameUrl: string; version: number };

/**
 * The frame for one artifact version and scene: loads a content token,
 * renews it in place before it expires (the page keeps running), and keeps
 * the frame's theme current. A renewal the server refuses, as for a person
 * removed from the artifact, ends the frame with an error.
 */
export function createArtifactFrame(options: {
  documentId: Accessor<string>;
  /** The version to show; the current one when `undefined`. */
  version: Accessor<number | undefined>;
  scene: Accessor<string | undefined>;
  theme: Accessor<FrameTheme>;
  /** The viewer's resolved theme tokens; none when the host has none. */
  themeTokens?: Accessor<FrameThemeTokens>;
  fetchView: ArtifactViewFetcher;
  /**
   * Always show the current version: renewals ask for the current one, and
   * when it is newer than the version shown the frame reloads on it instead
   * of taking the token. A public page's visitor never keeps an old version.
   */
  followCurrentVersion?: boolean;
  /** Every page message but `ready`, for the runtime bridge. */
  onPageMessage?: (message: Exclude<PageMessage, { kind: 'ready' }>) => void;
}) {
  const [target, setTarget] = createSignal<FrameTarget>();
  const [error, setError] = createSignal<unknown>();
  const [ready, setReady] = createSignal(false);
  const [runtime, setRuntime] = createSignal<string>();
  const [token, setToken] = createSignal<string>();
  let frameWindow: Window | null = null;

  const tokens = () => options.themeTokens?.() ?? NO_TOKENS;

  const post = (message: object) => {
    const current = target();
    if (!frameWindow || !current) return;
    frameWindow.postMessage(message, frameOrigin(current.frameUrl));
  };

  createEffect(
    on(
      [options.documentId, options.version, options.scene],
      ([id, version, scene]) => {
        setTarget(undefined);
        setError(undefined);
        setReady(false);
        setRuntime(undefined);
        frameWindow = null;

        let active = true;
        let timer: ReturnType<typeof setTimeout> | undefined;
        onCleanup(() => {
          active = false;
          clearTimeout(timer);
        });

        // Renewal names the version the frame shows, not "current": a save
        // while the page is open must not switch its files under it. A frame
        // that follows the current version asks for the current one instead,
        // and a token for a newer version opens that version's frame (a new
        // frame URL), since the page's files would no longer match it.
        const scheduleRenewal = (view: ArtifactViewResponse) => {
          timer = setTimeout(
            async () => {
              try {
                const renewed = await options.fetchView(
                  id,
                  options.followCurrentVersion ? undefined : view.version,
                  scene
                );
                if (!active) return;
                setToken(renewed.token);
                if (renewed.version === view.version) {
                  post(tokenMessage(renewed.token));
                } else {
                  setReady(false);
                  setTarget({
                    frameUrl: renewed.frameUrl,
                    version: renewed.version,
                  });
                }
                scheduleRenewal(renewed);
              } catch (cause) {
                if (active) setError(cause);
              }
            },
            renewalDelayMs(view.expiresAt, Date.now())
          );
        };

        const open = async () => {
          try {
            const view = await options.fetchView(id, version, scene);
            if (!active) return;
            setToken(view.token);
            setTarget({ frameUrl: view.frameUrl, version: view.version });
            scheduleRenewal(view);
          } catch (cause) {
            if (active) setError(cause);
          }
        };
        fireAndForget(open(), 'artifact-frame');
      }
    )
  );

  const postTheme = () =>
    post(themeMessage(untrack(options.theme), untrack(tokens)));

  createEffect(on([options.theme, tokens], postTheme, { defer: true }));

  const onMessage = (event: MessageEvent) => {
    const current = target();
    if (!current) return;
    const message = readFrameMessage(event, {
      window: frameWindow,
      origin: frameOrigin(current.frameUrl),
    });
    if (!message) return;
    if (message.kind === 'ready') {
      setRuntime(message.runtime);
      setReady(true);
      // The theme posted when the frame document loaded can reach the frame
      // before its page exists; the page starts in the light or dark the URL
      // names, and gets the tokens now.
      postTheme();
      return;
    }
    options.onPageMessage?.(message);
  };
  window.addEventListener('message', onMessage);
  onCleanup(() => window.removeEventListener('message', onMessage));

  return {
    /** The iframe's `src`, or `undefined` while the token loads. */
    src: () => {
      const current = target();
      // Untracked theme: a theme change is posted, not a reload.
      return current
        ? frameSrc(current.frameUrl, untrack(options.theme))
        : undefined;
    },
    /** The version shown. */
    version: () => target()?.version,
    loading: () => target() === undefined && error() === undefined,
    ready,
    /** The runtime contract the page loaded, once it said so. */
    runtime,
    /**
     * The current content token. A visitor's is their only proof for the
     * artifact's shared reads; it stays in the app.
     */
    token,
    /**
     * Give the page the person's keys. Call after focusing the iframe: the
     * frame document passes focus on.
     */
    focusPage() {
      post(focusMessage());
    },
    /** Pass `message` to the page through the frame document. */
    relay(message: object) {
      post(relayMessage(message));
    },
    error,
    /** Call from the iframe's `load`: the frame learns the app's origin. */
    attach(frame: Window | null) {
      frameWindow = frame;
      postTheme();
    },
  };
}
