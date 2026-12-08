# Sign-in

Read when a browser check needs a signed-in session, on the local stack or the hosted dev backend.

Unauthenticated sessions land on `/app/welcome`; a signed-in session opens `/app/home`.

## Local stack

Use this with `just run_local`.

1. Navigate to `/app`; it redirects to `/app/welcome`.
2. Click the button named `Continue with email`, and click again if no form appears in the next snapshot.
3. Fill the email textbox with any email and click `Continue`.
4. The local auth service returns the one-time code with the sign-in response and the app verifies it, so no code step appears; the code email still lands in Mailpit.
5. A first sign-in creates the user, seeds onboarding content, and lands on `/app/home`.

- **DO** use a new email for a fresh account and a known one to return to existing data.
- **DO** sign in with `Continue with Google` or `Continue with Microsoft` when the local stack runs the mail emulators, then pick a seeded user (such as `Ada Example`) on the emulator's account page.
- **DON'T** check more than five codes a minute for one address; the auth service then refuses with "Too many attempts", and requesting a new code does not lift the wait.

## Hosted dev backend

Use this with `bun run dev`.

- **DO** use email-code sign-in when the person can read the code from their inbox.
- **DO** inject a bearer token, as below, when an automated browser must sign in without the person.

## Bearer token injection (Playwright)

The app authenticates with cookies (`credentials: 'include'`) and the `ENABLE_BEARER_TOKEN_AUTH` flag is off by default, so add the `Authorization` header to requests yourself.

1. From `apps/web`, run `bun scripts/generate-access-token.ts` to print an access token; it needs `REFRESH_TOKEN` in `.env`, and `FUSIONAUTH_DOMAIN` defaults to the dev FusionAuth.
2. Before navigating, route API requests through a handler that adds the header.
3. Navigate to `http://localhost:<port>/app/home`.
4. If the first load redirects to `/app/welcome` before the route authenticates, `page.goto` the same URL again with `{ waitUntil: 'domcontentloaded' }`; it loads signed in.

Under `bun run dev`, hosted dev APIs are proxied on the page origin under `/__macro_dev/`, so one route pattern covers them; with `MACRO_DEV_PROXY=false` they go to `*.macro.com` directly and the pattern must match those hosts instead.

```js
async (page) => {
  const token = 'ACCESS_TOKEN';
  await page.route('**/__macro_dev/**', async (route) => {
    const headers = { ...route.request().headers(), Authorization: `Bearer ${token}` };
    await route.continue({ headers });
  });
}
```

- **DON'T** expect real-time updates: route interception covers HTTP only, so WebSockets stay unauthenticated.
- **DO** rely on this for most UI checks, and sign in normally when the check depends on live updates.
- **DON'T** paste or commit the access token or refresh token anywhere.
