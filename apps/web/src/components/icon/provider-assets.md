# Meeting provider marks

Use the provider marks at their original aspect ratio and colors. They identify
the linked conferencing service, not an endorsement. They remain the providers'
trademarks; the app's license does not relicense the marks.

Take replacement marks from the provider's current product page and record their exact asset URLs here.

| App asset | Official source | Download |
| --- | --- | --- |
| `google-meet-color.svg` | [Google Meet](https://meet.google.com/) and the [current Workspace product page](https://workspace.google.com/products/meet/) serve this 2026 icon | [Google product-logo SVG, 2026 v2](https://www.gstatic.com/images/branding/productlogos/meet_2026/v2/web/192px.svg) |
| `microsoft-teams-color.svg` | [Microsoft Teams](https://www.microsoft.com/en-us/microsoft-teams/group-chat-software) (`Teams logo` image) | [Microsoft Teams FY26 SVG](https://cdn-dynmedia-1.microsoft.com/is/content/microsoftcorp/Teams-Icon-FY26) |
| `zoom-color.svg` | [Zoom Brand Center](https://brand.zoom.com/), linked from the [Zoom media kit](https://www.zoom.com/en/about/media-kit/) | [Brand Center's color mark](https://media.ffycdn.net/us/zoom-video-communications/5qY73UJWnDjFh1hQsvZw.png?width=256) |

The Google SVG is the unmodified current product asset. Its paths and gradient
colors match the Workspace page's optimized `meet_2026-192px.optimized.svg` asset.
The Microsoft SVG retains its original geometry and colors; only its outer
viewBox and dimensions trim empty canvas so the mark fills the 18px box.
The Zoom SVG embeds the unchanged official PNG as image data. No marks were redrawn. The official
Zoom Brand Center supplies the current white `zm` monogram on blue, rather than
the provisional camera drawing in the frames.

Load gradient-bearing provider SVGs as image URLs, so their IDs cannot collide
with other inline SVGs in a composer or between multiple open composers.
