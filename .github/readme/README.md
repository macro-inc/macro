# README image assets

## Header

`logo.png` centers the supplied Frame 10 full lockup above a compact native
README title. The white logo is downscaled to 480 pixels wide on a dark backing;
the 512×70 asset displays at 256×35. A regular-weight paragraph avoids heading margins
and GitHub’s horizontal divider.

The nine images in `framed/` are made by the Macro video pipeline (`edit-pipeline/v2/projects/readme-shots`). Each
is a still from a scripted set that runs the real web app with invented data and teammates' first names, composed by
a Remotion still (`remotion/src/ReadmeShot.tsx`). The header banner (`header-banner-dark.png`, `header-banner-light.png`, picked by
GitHub's theme) is the wordmark, tagline and the app's own rail icons beside a large crop of Home from the same kind of still, on no background
(`bin/readme-banner.mjs`). Rename it when it changes: GitHub caches images by path.

- **Stage:** the videos' dark studio background on a 2400×1350 canvas with 40 px corners. Light stays on the
  stage: nothing is drawn over the app, so its colors are its own.
- **Headline:** each surface's line from macro.com, in Roboto Slab at weight 320 (the site's heading font).
  The header carries the Macro mark, wordmark and tagline instead, so the README has no separate logo.
- **Window:** the desktop app as filmed, with its own tab strip and the traffic lights in its corner. It is
  shown large (about 1.6× CSS) so the UI reads at README width, and runs off the bottom edge.
- **Clean stills:** filmed at 3× with the pointer parked on the tab strip, the Downloads button and
  scrollbars hidden. One surface per image unless the point is two things together (header, docs, agents).

To redo one: `./shoot.sh <set>` films its candidate moments (`shots.json`), set `use`, then `./compose.sh`.

## Star history

`star-history.py` embeds a GitHub stargazer timestamp snapshot through
December 1, 2026 (6,681 stars). It counts current stargazers, so removed stars
are absent from the historical totals.

Refresh the source timestamps with:

```sh
gh api --paginate -H 'Accept: application/vnd.github.star+json' \
  'repos/macro-inc/macro/stargazers?per_page=100' --jq '.[].starred_at'
```

Update `SERIES`, its snapshot comment, the axis bounds and month labels as
needed, and the root README's image description. From the repository root,
run `python3 .github/readme/star-history.py` to regenerate both SVG themes.
