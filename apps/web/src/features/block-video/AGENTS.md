# block-video

The review player video files open in, in the `video` block and Drive's detail
pane. People comment at a moment, on a region of a paused frame, or on the whole
video, through Macro's shared comments (`video` thread anchor: `timeMs`,
optional `region`). Not here: thread and composer UI (`lib/core/messages`,
`features/channel/Input`); anchor validation (`crates/comms/messages`).

## Start here

- `video-review.tsx`: the entry both hosts mount; the one desktop/touch switch.
- `primitives/create-video-review.ts`: threads, draft moment and region,
  timeline marks; `core/comments.ts`: ordering and frame/region geometry.
- `context/video-comments.ts`: the `VideoCommentStore` contract;
  `macro-video-review.tsx` wires the app's (`useMacroComments`).

## Gotchas

- Only `video-block.tsx` reads block state: Drive mounts the same review
  without a `<Block>`, so everything below takes props or the store.
- On touch the review pads for the pane's floating header and bottom bar
  (`--mobile-content-inset-top`/`-bottom`) and zeroes them inside, so a host
  never pads for them.
- The look mirrors `features/block-call`'s recording and transcript cards:
  change the two together. Controls sit under the frame, never over it, so a
  region can be drawn anywhere on a paused frame.
- The desktop view owns whether comments show and renders both toggles (player
  controls, and the host's `headerActions` slot).
- Regions are stored as frame fractions; `RegionLayer` covers exactly the drawn
  frame (`frameRect`), not the letterboxed stage. Position through it.
- Region opacity is an accessor read as playback moves (`regionOpacity`), so a
  box keeps its element; below half opacity it takes no press.
- A drawn region remembers its frame (`DraftRegion.timeMs`): the comment posts
  there even if playback moved.
- Render lists by thread id (`listedIds`), never thread object: the store
  rebuilds every thread on any change, which would drop a reply being written.
- Register player keys with the hotkey engine on the player's scope
  (`video-stage.tsx`); a raw `keydown` never sees keys another scope owns.
- Timeline marks and the slider thumb share one track width; keep the marks'
  container unpadded.
- Playback is `block-call`'s `createRecordingPlayback`; it accepts only
  `RECORDING_PLAYBACK_RATES`.

## Checks

From `apps/web`:

- `bun run test -- src/features/block-video`
- `bunx playwright test --config src/features/block-video/browser-test/playwright.config.ts`
  (not run in CI; run it before you push)
