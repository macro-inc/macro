# Web auth & reload lifecycle

Browser and native sign-in, session logout, login storage hints, and OTA reload
holds (`src/lib/core/auth/`, `src/lib/core/util/reloadForNewerBuild.ts`).

## Gotchas

- **Login hints & confirmed 401:** Write `syncLoginStorage(true)` before hosted
  SSO redirects and on native code redemption (session cookies are HttpOnly /
  native-jar). On a confirmed 401, disable cache sessions and clear login hints.
- **Sign-out order:** `signOutDevice` (`logout.ts`) suspends refreshes and
  closes Soup sockets before `POST /logout` so late responses cannot repopulate
  the cache after sign-out.
- **OTA reload holds:** Wrap unsaved drafts and native auth sheets in
  `holdAutomaticReload` / `createAutomaticReloadHold` so build-update reloads
  wait until the flow completes.
- **Desktop OAuth callbacks:** Keep desktop OAuth consent in the system browser
  returning via `macro://` (`macro:///inbox-link-callback`,
  `macro:///github-link-callback`).

## Checks

- `bun run test src/lib/core/auth src/lib/core/util/reloadForNewerBuild.test.ts`
  (from `apps/web`)
