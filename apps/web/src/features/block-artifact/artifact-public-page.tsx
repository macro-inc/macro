/**
 * The public page, `/app/artifact/:id/public`: an artifact's current version
 * as a visitor gets it, in the focused shell with no app chrome. Someone
 * signed in who gets their own view (a member of the owner's organization, or
 * anyone with a grant of their own) is sent to the artifact itself; the
 * service decides, by answering or refusing their own view. Everyone else,
 * signed in or not, stays here as a visitor. `?preview=true` is its owner's
 * View as visitor, which works before the link is public.
 */
import { liveThemeMode } from '@app/features/theme/signals/themeSignals';
import { t } from '@app/lib/i18n';
import { TraceFlow, usePending } from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import { setPostLoginRedirect } from '@core/util/postLoginRedirect';
import { thrownResultErrorHasCode } from '@core/util/result';
import Eye from '@icon/system/regular/eye.svg';
import { useNavigate, useSearchParams } from '@solidjs/router';
import { Button, Layer } from '@ui';
import {
  createEffect,
  createResource,
  createSignal,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { ArtifactFrame } from './components/artifact-frame';
import { ReportDialog } from './components/report-dialog';
import { createArtifactFrame } from './primitives/create-artifact-frame';
import { fetchArtifactView } from './queries/artifact';
import {
  fetchVisitorView,
  reportArtifact,
  type VisitorViewMode,
} from './queries/public';

/** Refusals that mean the page doesn't serve to this viewer. */
const UNAVAILABLE_CODES = ['NOT_FOUND', 'FORBIDDEN', 'UNAUTHORIZED'];

function isUnavailable(error: unknown): boolean {
  return UNAVAILABLE_CODES.some((code) =>
    thrownResultErrorHasCode(error, code)
  );
}

/** Sign in, then come back to this page, as other deep links do. */
function SignInButton() {
  const navigate = useNavigate();
  return (
    <Button
      variant="secondary"
      size="sm"
      onClick={() => {
        setPostLoginRedirect(window.location.href);
        navigate('/login');
      }}
    >
      {t('artifacts.publicSignIn')}
    </Button>
  );
}

/** What every public page says about itself, as a public form's footer does. */
function PublicFooter(props: { onReport: () => void }) {
  return (
    <footer class="flex flex-col gap-1 px-4 py-4 text-center text-[11px] text-ink-muted">
      <p>{t('artifacts.publicMadeByUser')}</p>
      <p>{t('artifacts.publicNoPasswords')}</p>
      <p>
        <button type="button" class="hover:underline" onClick={props.onReport}>
          {t('artifacts.reportPage')}
        </button>
      </p>
    </footer>
  );
}

function ArtifactPublicContent(props: {
  artifactId: string;
  mode: VisitorViewMode;
}) {
  const navigate = useNavigate();
  const userId = useUserId();
  const [name, setName] = createSignal<string>();
  const [reporting, setReporting] = createSignal(false);

  // A visitor always gets the current version: a renewal that brings a newer
  // one reloads the frame on it.
  const frame = createArtifactFrame({
    documentId: () => props.artifactId,
    version: () => undefined,
    scene: () => undefined,
    theme: liveThemeMode,
    followCurrentVersion: true,
    fetchView: async (documentId) => {
      const view = await fetchVisitorView(props.mode, documentId);
      setName(view.name);
      return view;
    },
  });
  usePending('artifact.view', frame.loading);
  usePending(
    'artifact.frame',
    () => !frame.loading() && !frame.ready() && frame.error() === undefined
  );

  return (
    <Layer depth={1}>
      <main class="flex h-full min-h-0 flex-col bg-canvas-base text-ink touch:pt-(--safe-top) touch:pb-(--mobile-content-inset-bottom)">
        <Show when={props.mode === 'preview'}>
          <div class="flex items-center justify-between gap-2 border-b border-edge-muted px-4 py-2 text-sm text-ink-muted">
            <span class="flex items-center gap-2">
              <Eye class="size-4" />
              {t('artifacts.visitorPreview')}
            </span>
            <Button
              variant="secondary"
              size="sm"
              onClick={() =>
                navigate(`/artifact/${encodeURIComponent(props.artifactId)}`)
              }
            >
              {t('common.back')}
            </Button>
          </div>
        </Show>
        <Switch>
          <Match when={isUnavailable(frame.error())}>
            <div class="flex flex-1 flex-col items-center justify-center gap-2 px-4 py-16 text-center">
              <h1 class="text-base font-semibold">
                {t('artifacts.publicUnavailable')}
              </h1>
              <p class="text-sm text-ink-muted">
                {t('artifacts.publicUnavailableDetail')}
              </p>
            </div>
          </Match>
          <Match when={true}>
            <header class="flex items-center justify-between gap-3 px-4 py-3">
              <h1 class="min-w-0 truncate text-base font-semibold">{name()}</h1>
              <Show when={props.mode === 'public' && !userId()}>
                <SignInButton />
              </Show>
            </header>
            <div class="flex min-h-80 flex-1 px-4">
              <div class="relative min-h-0 flex-1 overflow-hidden rounded-xl border border-edge-muted">
                <Switch>
                  <Match when={frame.error()}>
                    <div class="flex size-full items-center justify-center p-6 text-sm text-ink-muted">
                      {t('artifacts.loadFailed')}
                    </div>
                  </Match>
                  <Match when={frame.src()}>
                    {(src) => (
                      <ArtifactFrame
                        src={src()}
                        title={name() ?? t('artifacts.frameTitle')}
                        onLoad={frame.attach}
                      />
                    )}
                  </Match>
                  <Match when={frame.loading()}>
                    <div class="flex size-full items-center justify-center p-6 text-sm text-ink-muted">
                      {t('artifacts.loading')}
                    </div>
                  </Match>
                </Switch>
              </div>
            </div>
            <PublicFooter onReport={() => setReporting(true)} />
          </Match>
        </Switch>
      </main>
      <ReportDialog
        open={reporting()}
        onOpenChange={setReporting}
        onSend={(reason) => reportArtifact(props.artifactId, reason)}
      />
    </Layer>
  );
}

/**
 * Whether a signed-in person opens the artifact as themselves. The service
 * gives their own view only to the owner's organization and to people with a
 * grant of their own, and refuses everyone else, who stay visitors.
 */
async function opensAsThemselves(artifactId: string): Promise<boolean> {
  try {
    await fetchArtifactView(artifactId, undefined, undefined);
    return true;
  } catch {
    return false;
  }
}

/**
 * Not behind the artifacts flag: visitors are outside the rollout. The
 * service answers whether the page serves.
 */
export function ArtifactPublicPage(props: { artifactId: string }) {
  const [searchParams] = useSearchParams();
  const navigate = useNavigate();
  const userId = useUserId();
  const mode = (): VisitorViewMode =>
    searchParams.preview === 'true' ? 'preview' : 'public';
  // Signed out, or the owner's preview, never asks: they are visitors.
  const [ownView] = createResource(
    () => (mode() === 'public' && userId() ? props.artifactId : undefined),
    opensAsThemselves
  );
  const visitor = () =>
    mode() === 'preview' || !userId() || ownView() === false;
  createEffect(() => {
    if (ownView() === true) {
      navigate(`/artifact/${encodeURIComponent(props.artifactId)}`, {
        replace: true,
      });
    }
  });
  return (
    <TraceFlow
      name="view.artifact-public"
      key={() => `${props.artifactId}:${mode()}`}
      attributes={{
        'artifact.id': props.artifactId,
        'artifact.preview': mode() === 'preview',
      }}
    >
      {/* Switching to or from the preview opens the page again. */}
      <Show when={visitor() && mode()} keyed>
        {(current) => (
          <ArtifactPublicContent artifactId={props.artifactId} mode={current} />
        )}
      </Show>
    </TraceFlow>
  );
}
