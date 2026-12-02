import { liveThemeMode } from '@app/features/theme/signals/themeSignals';
import {
  frameThemeTokens,
  watchAppTheme,
} from '@app/features/theme/utils/frame-theme';
import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { deepEqual } from '@core/util/compareUtils';
import { debounce } from '@core/util/debounce';
import { onElementConnect } from '@core/util/onElementConnect';
import {
  createEffect,
  createSignal,
  Match,
  on,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import type { FrameThemeTokens } from '../core/frame-message';
import {
  type ArtifactViewFetcher,
  createArtifactFrame,
} from '../primitives/create-artifact-frame';
import { createArtifactRuntime } from '../primitives/create-artifact-runtime';
import {
  fetchArtifactView,
  isLinkOnly,
  useArtifact,
} from '../queries/artifact';
import { ArtifactFrame } from './artifact-frame';
import { ConsentNotice } from './consent-notice';

/** Where an artifact's page shows. */
export type ArtifactHost = 'page' | 'embed';

export type ArtifactSurfaceProps = {
  documentId: string;
  /** The version to show; the current one when `undefined`. */
  version?: number;
  /** The scene to open; `index.html` when `undefined`. */
  scene?: string;
  /** The props an embed sets, which the page reads as `macro.props`. */
  props?: Record<string, unknown>;
  /** `page` for the artifact's own block, `embed` inside a document. */
  host: ArtifactHost;
  /** Whether the person is presenting the page full screen. */
  presenting?: boolean;
  /** `false` shows the page live but lets it take no input (a phone embed). */
  interactive?: boolean;
  /** The height of the page's content, whenever the page reports it. */
  onContentHeight?: (height: number) => void;
  /** The version the frame shows, once it is known. */
  onVersion?: (version: number) => void;
  /**
   * A visitor on a public link: no credential, and the page gets only shared
   * reads; everything else answers "Sign in to see this".
   */
  visitor?: boolean;
  /**
   * How the frame's view is fetched; a person's own by default. The public
   * page passes the visitor's.
   */
  fetchView?: ArtifactViewFetcher;
  /** Always show the current version, as a visitor gets it. */
  followCurrentVersion?: boolean;
  /**
   * A card's preview on the Artifacts page: the current version, live but
   * taking no input, as a visitor sees it. The page gets no credential and
   * nothing but its shared reads, which the person's own session reads, and
   * never asks for consent. Loading and refusals show nothing, so the card's
   * placeholder shows through. Fixed for the surface's life.
   */
  preview?: boolean;
  /** Once the page said it is ready, or once it could not be shown. */
  onLoadState?: (state: 'ready' | 'failed') => void;
  /**
   * The person opens this artifact only as a visitor on its public link (the
   * service refused their own view), so the host sends them to the public
   * page.
   */
  onLinkOnly?: () => void;
};

const NO_PROPS: Record<string, unknown> = {};

/** How long the app's theme must stay put before its tokens are read again. */
const THEME_READ_DELAY_MS = 100;

function Notice(props: { text: string }) {
  return (
    <div class="flex size-full items-center justify-center p-6 text-sm text-ink-muted">
      {props.text}
    </div>
  );
}

/**
 * One artifact page in Macro's frame: the content token and its renewal, the
 * theme, and the runtime bridge that performs the page's requests. The
 * artifact block and a document embed both show a page through this.
 */
export function ArtifactSurface(props: ArtifactSurfaceProps) {
  // A visitor holds no session to read the artifact with; their surface
  // needs nothing from it (no own database, and the name comes with the
  // public view). A preview lends the page nothing either.
  const artifact = useArtifact(
    () => props.documentId,
    () => props.visitor !== true && props.preview !== true
  );
  // Fixed for the surface's life.
  const preview = props.preview === true;
  // The viewer's theme tokens, read where the frame sits (its layer's
  // surface), and read again whenever the app's theme may have changed.
  let tokenSource: Element | undefined;
  const [themeTokens, setThemeTokens] = createSignal<FrameThemeTokens>(
    frameThemeTokens(document.documentElement),
    { equals: deepEqual }
  );
  const readThemeTokens = () => {
    const source =
      tokenSource?.isConnected === true
        ? tokenSource
        : document.documentElement;
    setThemeTokens(frameThemeTokens(source));
  };
  // The root's style also carries layout values that change many times a
  // second (`--dvh` while a keyboard opens), so a burst reads once.
  onCleanup(watchAppTheme(debounce(readThemeTokens, THEME_READ_DELAY_MS)));

  let runtime: ReturnType<typeof createArtifactRuntime> | undefined;
  const frame = createArtifactFrame({
    documentId: () => props.documentId,
    version: () => props.version,
    scene: () => props.scene,
    theme: liveThemeMode,
    themeTokens,
    fetchView: props.fetchView ?? fetchArtifactView,
    followCurrentVersion: props.followCurrentVersion ?? preview,
    onPageMessage: (message) => runtime?.onPageMessage(message),
  });
  runtime = createArtifactRuntime({
    documentId: () => props.documentId,
    host: () => props.host,
    visitor: () => props.visitor === true,
    preview: () => preview,
    props: () => props.props ?? NO_PROPS,
    presenting: () => props.presenting === true,
    ownDatabaseId: () =>
      artifact.isSuccess ? (artifact.data.databaseId ?? undefined) : undefined,
    runtime: frame.runtime,
    token: frame.token,
    relay: frame.relay,
    onContentHeight: (height) => props.onContentHeight?.(height),
  });
  const session = runtime.session;
  usePending('artifact.view', frame.loading);
  // A refused view never gets ready; it ends the phase with its notice.
  usePending(
    'artifact.frame',
    () => !frame.loading() && !frame.ready() && frame.error() === undefined
  );

  createEffect(
    on([frame.ready, frame.error], ([ready, error]) => {
      if (error !== undefined) props.onLoadState?.('failed');
      else if (ready) props.onLoadState?.('ready');
    })
  );

  createEffect(
    on(frame.error, (error) => {
      // Only the link-only refusal; any other refusal keeps the no-access
      // state.
      if (error !== undefined && isLinkOnly(error)) props.onLinkOnly?.();
    })
  );

  // A presented page takes the person's keys at once (its own slides step
  // with the arrows): focus the frame document, which passes focus on.
  let frameHost: HTMLElement | undefined;
  createEffect(
    on(
      () => props.presenting === true,
      (presenting) => {
        if (!presenting) return;
        frameHost?.querySelector('iframe')?.focus();
        frame.focusPage();
      },
      { defer: true }
    )
  );

  const interactive = () => !preview && props.interactive !== false;

  createEffect(
    on(frame.version, (version) => {
      if (version !== undefined) props.onVersion?.(version);
    })
  );

  return (
    <Switch>
      <Match when={frame.error()}>
        <Show when={!preview}>
          <Notice text={t('artifacts.loadFailed')} />
        </Show>
      </Match>
      <Match when={frame.src()}>
        {(src) => (
          <div
            ref={(element) => {
              // Computed styles are empty until the element is attached.
              frameHost = element;
              onElementConnect(element, () => {
                tokenSource = element;
                readThemeTokens();
              });
            }}
            class="relative size-full"
            classList={{ 'pointer-events-none': !interactive() }}
            // Taking no input includes the keyboard and assistive tech.
            inert={interactive() ? undefined : true}
          >
            <ArtifactFrame
              src={src()}
              title={t('artifacts.frameTitle')}
              onLoad={frame.attach}
            />
            <Show
              when={
                !props.visitor &&
                !preview &&
                !session().linkOnly() &&
                frame.runtime() === '2'
              }
            >
              <ConsentNotice
                host={props.host}
                state={session().consent()}
                onReview={() => session().review()}
              />
            </Show>
          </div>
        )}
      </Match>
      <Match when={frame.loading() && !preview}>
        <Notice text={t('artifacts.loading')} />
      </Match>
    </Switch>
  );
}
