# Video review browser fixture

This entry mounts the real `VideoReview` over a bundled 20-second clip
(`sample.webm`) with comments kept in memory, under the providers the app
shell gives every page. Threads render with the app's `MessageThread` and the
composer is the app's `ChannelInput`, so the panel looks as it does in the
app; only where comments are kept differs (replying is off, since replies go
to the message service). It loads no authentication, document storage, or
message service: the regressions answer every hosted request as signed out.
A bar above the review stands in for the app's header and holds the review's
Comments toggle. It verifies the player, the timeline, the comments panel, and
region drawing, not storage, permissions, or where the app's header puts the
toggle.

From `apps/web`:

```sh
bunx vite --config src/features/block-video/browser-test/vite.config.ts --port 3147
```

Open `http://127.0.0.1:3147/`. Query parameters:

- `?seed`: start with comments from someone else (one on a region, two close
  together, one on the whole video);
- `?readonly`: a viewer who may not comment;
- `?unsupported`: a format with nothing to play;
- `?width=600px`: the width of the pane the review sits in;
- `?pane`: the header bar and a bottom bar float over the review, with their
  heights reserved as the app does on touch;
- `?theme=light`: the light theme.

Test-only `window.videoFixture`: `threads()`, `arrive(text, anchor)` (someone
else comments; `anchor` is `{ timeMs, region }` or `null`), and
`follow(threadId)` (a followed comment link).

Run the regressions (the configuration starts or reuses the fixture;
`VIDEO_BROWSER_PORT` picks another port than 3147, so checkouts running side
by side do not share a server):

```sh
bunx playwright test --config src/features/block-video/browser-test/playwright.config.ts
```

The `desktop` project runs the desktop view at 1440×900; `phone` runs the
touch view on an emulated iPhone. These do not run in CI.
