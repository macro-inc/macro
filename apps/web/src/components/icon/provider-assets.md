# Meeting provider marks

Use the provider marks at their original aspect ratio and colors. They identify
the linked conferencing service, not an endorsement. They remain the providers'
trademarks; the app's license does not relicense the marks.

| App asset | Official source | Download |
| --- | --- | --- |
| `google-meet-color.svg` | [Google brand resources](https://about.google/brand-resource-center/logos-list/) and [Google Meet](https://workspace.google.com/products/meet/) | [Google product-logo SVG](https://fonts.gstatic.com/s/i/productlogos/meet_2020q4/v6/192px.svg) |
| `microsoft-teams-color.svg` | [Microsoft Teams](https://www.microsoft.com/en-us/microsoft-teams/group-chat-software) (`Teams logo` image) | [Microsoft Teams FY26 SVG](https://cdn-dynmedia-1.microsoft.com/is/content/microsoftcorp/Teams-Icon-FY26) |
| `zoom-color.svg` | [Zoom Brand Center](https://brand.zoom.com/), linked from the [Zoom media kit](https://www.zoom.com/en/about/media-kit/) | [Brand Center's color mark](https://media.ffycdn.net/us/zoom-video-communications/5qY73UJWnDjFh1hQsvZw.png?width=256) |

The Google and Microsoft SVGs retain their original geometry and colors; only
the outer viewBox and dimensions trim empty canvas so the marks fill the 18px box.
The Zoom SVG embeds the unchanged official PNG as image data. No marks were redrawn. The official
Zoom Brand Center supplies the current white `zm` monogram on blue, rather than
the provisional camera drawing in the frames.

Load gradient-bearing provider SVGs as image URLs, so their IDs cannot collide
with other inline SVGs in a composer or between multiple open composers.
