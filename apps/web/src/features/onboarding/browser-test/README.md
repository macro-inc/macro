# Onboarding browser tests

The fixture mounts the real onboarding views under `OnboardingProvider` with the
fake backend from `tests/fake-onboarding-context.ts`. No module is aliased or
mocked, and nothing touches the network: the only difference from production is
the context the provider receives.

The bounded teammate source has separate real-query/team-step composition coverage
in `src/lib/core/internal/browser-test/onboarding-contacts.browser.e2e.ts`, including
empty continuation pages, the six-email bound and manual edits during refreshes.
That fixture replaces transport and auth/team services, not the query or form.

The fake world is persisted in sessionStorage, so the full-page round-trips are
real page loads. Google or Microsoft sign-up, inbox OAuth, and native GitHub account linking
reload into the flow, and
checkout returns on Stripe's success or cancel leg. Leaving onboarding renders
a `landed` marker showing where the app would have navigated.

Run the suite from `apps/web` (the config starts or reuses the fixture server).
Add `--ui` to watch and step through each test, or `--headed` to see the browser:

```sh
bunx playwright test --config src/features/onboarding/browser-test/playwright.config.ts
```

To click through by hand, start the fixture and open `http://127.0.0.1:3021/`:

```sh
bunx vite --config src/features/onboarding/browser-test/vite.config.ts
```

- Add `&theme=cream` or `&theme=dark` to preview either palette. Without an override,
  the fixture follows the system color scheme. Overrides survive simulated redirects.
- `/?view=signup` shows the signed-out slides; Google or Microsoft sign-up continues into the flow.
- `/?view=flow&next=/channel/x` shows the signed-in flow with a deep link.
- `/?view=flow&step=team&domainTeam=Acme` offers the team open to the viewer's
  email domain on the team step. It seeds a fresh fixture session only.
- `/?view=flow&step=plan&handoff` finishes on the phone-browser last screen,
  "Macro is better on desktop", instead of landing in the app; `&handoff=android`
  shows the Google Play button.
- `/?view=flow&teamsLatency=800` holds only the team list for that long, as the
  app's fresh read on entry does; seed `teams` with another `ownerId` to see a
  teammate's welcome.
- `/?view=flow&step=plan` opens that step. `step` must be a current step name.
  Progress is stored in localStorage, so a later load without the query stays
  on the saved step. Saved progress wins over `step`.

Tests seed the world through `openFixture` in `fixture-page.ts`. They read the
world and the recorded analytics through `window.onboardingFixture`, and change
it in place with its `update` (the routines test streams suggestions in that
way). Set `PROOF_DIR` to save that test's screenshots there.

Connector logos under `public/connector-icons` are snapshots from Pipedream's
public app directory. `../tests/connector-icons.json` records each original page
and image URL.
The fixture uses these real logos locally, so browser tests need no image network
access. Production uses verified featured metadata and each live directory
response's `icon_url`. The fake flow is not proof of a working third-party OAuth
grant or tool call; Slack release verification requires both against a real account.
