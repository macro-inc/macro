import { navigableAppPath } from '@app/features/agent-navigation/core/navigable-routes';
import { t } from '@app/lib/i18n';
import {
  type PaneId,
  type SplitRouter,
  useRouteParams,
  useSplitRouter,
} from '@app/lib/split-router';
import { PaneContext } from '@app/lib/split-router/solid/context';
import { privateLinkRoute } from '@app/routes/routes';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { usePageViewTracking } from '@components/app/split-layout/split-router/app-route-shell';
import { useIsAuthenticated } from '@core/auth';
import { useEmail } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { setPostLoginRedirect } from '@core/util/postLoginRedirect';
import {
  isPrivateLinkNotFound,
  resolvePrivateLinkQueryOptions,
} from '@queries/private-links/private-links';
import { useNavigate } from '@solidjs/router';
import { useQuery } from '@tanstack/solid-query';
import { onMount, useContext } from 'solid-js';
import type {
  PrivateLinkOpenerSources,
  PrivateLinkResolution,
} from './context/contracts';
import { isPrivateLinkToken } from './core/private-link';
import { PrivateLinkOpener } from './views/private-link-opener';

/**
 * Shows `path` in place of the link, so Back skips it. Only paths on routes
 * agents may open are shown (`navigableAppPath`): a link never lands on a
 * route with side effects. A lone pane follows the path as a URL, which keeps
 * the query a view reads on arrival (a channel message to scroll to); beside
 * other panes, only this pane changes.
 */
function openInPane(
  router: SplitRouter,
  pane: PaneId | undefined,
  path: string
): boolean {
  const target = navigableAppPath(router.routes, path);
  if (!target) return false;

  const navigation =
    !pane || router.panes().length === 1
      ? router.navigate(path, { replace: true })
      : router.navigatePane(
          pane,
          { location: target.location },
          { replace: true }
        );
  fireAndForget(Promise.resolve(navigation), 'private-link');
  return true;
}

/** Opens `/app/l/:token`; works with `enable-private-links` off, so shared links keep opening. */
export function PrivateLinkRouteView() {
  const params = useRouteParams(privateLinkRoute);
  const router = useSplitRouter();
  const pane = useContext(PaneContext);
  const navigate = useNavigate();
  const authenticated = useIsAuthenticated();
  const email = useEmail();
  const panel = useSplitPanel();
  usePageViewTracking('private-link');
  onMount(() => panel?.handle.setDisplayName(t('privateLinks.pageTitle')));

  const token = () =>
    isPrivateLinkToken(params.token) ? params.token : undefined;
  const query = useQuery(() =>
    resolvePrivateLinkQueryOptions(token(), authenticated() === true)
  );

  const resolution = (): PrivateLinkResolution => {
    // A malformed token is no link at all, which reads as no access.
    if (!token()) return { status: 'not-found' };
    if (query.isSuccess) return { status: 'resolved', path: query.data.path };
    if (query.isError) {
      return isPrivateLinkNotFound(query.error)
        ? { status: 'not-found' }
        : { status: 'failed' };
    }
    return { status: 'pending' };
  };

  const sources: PrivateLinkOpenerSources = {
    authenticated,
    email,
    resolution,
    retry: () => fireAndForget(query.refetch(), 'private-link'),
    open: (path) => openInPane(router, pane?.pane(), path),
    signIn: () => {
      // Restored after authentication, as other deep links are.
      setPostLoginRedirect(window.location.href);
      navigate('/login');
    },
  };

  return <PrivateLinkOpener sources={sources} />;
}
