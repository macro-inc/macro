# Saved call detail

## What it is

Saved call recordings, transcripts, summary Markdown, and read-only discussion.
Live call UI lives in `features/channel/Call`.

## Start here

- `views/CallDetailView.tsx`: route hosts, query, header, and loading states.
- `views/call-recording-header.tsx` + `views/mobile/call-recording-header.tsx`:
  desktop and touch headers (switched in `component/CallBlockAdapter.tsx`).
- `component/CallRecording/CallRecordingBody.tsx` + `CallRecordingRoot.tsx`:
  playback, transcript, responsive composition, and floating `SidePanel.Layout`.
- `component/CallTranscript.tsx` + `component/sidepanel/CallSidePanelSections.tsx`:
  transcript timeline and metadata/sharing sections.
- `primitives/recording-*.ts` + `primitives/transcript-*.ts`: playback, controls,
  layout, and transcript follow/scroll state.
- `core/recording-chat.ts` + `core/recording-parts.ts`: playable parts, pause
  gaps, and timeline offsets.

## Scope & boundaries

- Read records via `useCallRecordQuery` (composite recording only; separate
  historical camera tracks/captions are not exposed) and discussion via
  `CallDiscussionHistory`'s source slot.
- `features/block-video` mirrors this layout's cards and rows — update shared
  styling in both.

## Gotchas

- **Single mounted media & transcript:** Keep one `<video>` element and one
  mounted transcript across summary/transcript/chat tabs and responsive width
  crossings (1108px desktop split) so playback position, idle controls, and
  transcript follow state survive.
- **Multi-part recordings:** Play stopped/resumed `recordingParts` sequentially
  in that single element (`core/recording-parts.ts`, `recording-timeline.ts`) on
  one continuous clock from part 1, rendering gaps as `Recording paused` rows.
- **Fullscreen & mobile ownership:** Fullscreen the recording workspace (keeping
  video + transcript on desktop; native iOS stays video-only). Use `FloatRegion`
  for phone playback controls instead of mutating global dock state.
- **Join vs Call again:** Keep live `Join` bound to the displayed call ID;
  `Call again` is a distinct new-session action.
- **Summary & tags:** Render summary Markdown unchanged (never infer sections).
  Keep entity-tag property reads inside a local `<Suspense>` boundary.

## Checks

From `apps/web`:

- `bun run test -- src/features/block-call src/components/ui/components/ProgressPill.test.ts --maxWorkers=1`
- `bun run type-check`

## Related

- `docs/agent-guide/calls.md` · `.agents/rules/web/mobile.md` ·
  `.agents/rules/web/design-system.md`
