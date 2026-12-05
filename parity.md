# Skeleton height parity

Generated 2026-12-05T12:25:26.893Z by rig/report.mjs.

For every loading indicator on screen in the frozen loading frame (the new `Skeleton.Root` = `[role=status][aria-busy=true]`, plus legacy skeleton/spinner/busy markup), the rig records its bounding-box height, then after the data is released measures what fills the same region: the union of its old parent's children, or the element under its centre when the parent was replaced. `ok` = within ±10%.

Caveats: the region heuristic is reliable for lists, sections and panels. Rows marked `full-pane (heuristic)` measure a pane-sized skeleton against whatever the old parent holds afterwards (often just a header), and `small/empty content` rows compare a multi-row skeleton with an empty state or a single seeded item — check those in the gallery, not by the number. `skeleton taller than viewport` is a real overflow worth a look.

## before

150 captures, 141 indicators (2 Skeleton.Root), 139 measurable, 66 within ±10%.

| surface | viewport | theme | indicator | label | skeleton h | content h | Δ | verdict |
| --- | --- | --- | --- | --- | ---: | ---: | ---: | --- |
| activity | desktop | light | legacy | overflow-hidden rounded-lg border border | 227 | 33 | -194 | content shorter · small/empty content (heuristic) |
| activity | phone | light | legacy | overflow-hidden rounded-lg border border | 234 | 33 | -201 | content shorter · small/empty content (heuristic) |
| agent-setup | desktop | light | none | no indicator on screen | | | | n/a |
| agent-setup | phone | light | none | no indicator on screen | | | | n/a |
| agents-archive | desktop | light | legacy | Conversations | 613 | 613 | 0 | ok |
| agents-archive | desktop | light | legacy | Loading conversations | 96 | 84 | -12 | content shorter |
| agents-archive | phone | light | legacy | Loading conversations | 132 | 618 | 486 | content taller |
| agents | desktop | light | legacy | Conversations | 613 | 613 | 0 | ok |
| agents | phone | light | legacy | Loading conversations | 132 | 476 | 344 | content taller |
| calendar-day | desktop | light | legacy | Loading tasks | 64 | 194 | 130 | content taller |
| calendar-day | desktop | light | legacy | Loading booking links… | 32 | 66 | 34 | content taller |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-month | desktop | light | legacy | Loading tasks | 64 | 194 | 130 | content taller |
| calendar-month | desktop | light | legacy | Loading booking links… | 32 | 66 | 34 | content taller |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-week | desktop | dark | legacy | Loading tasks | 64 | 194 | 130 | content taller |
| calendar-week | desktop | dark | legacy | Loading booking links… | 32 | 66 | 34 | content taller |
| calendar-week | desktop | light | legacy | Loading tasks | 64 | 194 | 130 | content taller |
| calendar-week | desktop | light | legacy | Loading booking links… | 32 | 66 | 34 | content taller |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| channel-cold | desktop | light | legacy | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel-cold | desktop | light | legacy | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel-cold | desktop | light | legacy | Loading conversation | 838 | 66 | -772 | content shorter · full-pane (heuristic) |
| channel-dm | desktop | light | legacy | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel-dm | desktop | light | legacy | Loading conversation | 838 | 838 | 0 | ok |
| channel-dm | phone | light | legacy | Loading conversation | 844 | 844 | 0 | ok |
| channel-thread | desktop | light | legacy | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel-thread | desktop | light | legacy | Loading conversation | 838 | 838 | 0 | ok |
| channel-thread | phone | light | legacy | Loading conversation | 844 | 844 | 0 | ok |
| channel | desktop | dark | legacy | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel | desktop | dark | legacy | Loading conversation | 838 | 838 | 0 | ok |
| channel | desktop | light | legacy | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel | desktop | light | legacy | Loading conversation | 838 | 838 | 0 | ok |
| channel | phone | dark | legacy | Loading conversation | 844 | 844 | 0 | ok |
| channel | phone | light | legacy | Loading conversation | 844 | 844 | 0 | ok |
| channels-list | desktop | dark | legacy | Loading more conversations | 96 | 62 | -34 | content shorter |
| channels-list | desktop | light | legacy | Loading more conversations | 96 | 62 | -34 | content shorter |
| channels-list | phone | dark | none | no indicator on screen | | | | n/a |
| channels-list | phone | light | none | no indicator on screen | | | | n/a |
| crm-companies | desktop | light | legacy | Loading CRM list | 248 | 838 | 590 | content taller |
| crm-companies | phone | light | legacy | Loading CRM list | 272 | 728 | 456 | content taller |
| database-board | desktop | light | Skeleton.Root | Loading board | 732 | 772 | 40 | ok |
| database-board | phone | light | Skeleton.Root | Loading board | 527 | 571 | 44 | ok |
| database-cold | desktop | light | none | no indicator on screen | | | | n/a |
| database-table | desktop | dark | none | no indicator on screen | | | | n/a |
| database-table | desktop | light | none | no indicator on screen | | | | n/a |
| database-table | phone | dark | none | no indicator on screen | | | | n/a |
| database-table | phone | light | none | no indicator on screen | | | | n/a |
| doc-ai | desktop | light | none | no indicator on screen | | | | n/a |
| doc-ai | phone | light | none | no indicator on screen | | | | n/a |
| doc-canvas | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-canvas | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 20 | 8 | content taller · small/empty content (heuristic) |
| doc-canvas | desktop | light | legacy | Loading canvas | 26 | 32 | 6 | content taller · small/empty content (heuristic) |
| doc-canvas | phone | light | none | no indicator on screen | | | | n/a |
| doc-code | desktop | dark | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-code | desktop | dark | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 28 | 16 | content taller · small/empty content (heuristic) |
| doc-code | desktop | dark | legacy | Loading code document | 28 | 21 | -7 | content shorter · small/empty content (heuristic) |
| doc-code | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-code | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 28 | 16 | content taller · small/empty content (heuristic) |
| doc-code | desktop | light | legacy | Loading code document | 28 | 21 | -7 | content shorter · small/empty content (heuristic) |
| doc-code | phone | dark | none | no indicator on screen | | | | n/a |
| doc-code | phone | light | none | no indicator on screen | | | | n/a |
| doc-fig | desktop | light | legacy | fig-opening | 837 | 837 | 0 | ok |
| doc-fig | phone | light | legacy | fig-opening | 843 | 45 | -798 | content shorter · full-pane (heuristic) |
| doc-image | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-image | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 20 | 8 | content taller · small/empty content (heuristic) |
| doc-image | desktop | light | legacy | Loading image | 22 | 639 | 617 | content taller |
| doc-image | phone | light | none | no indicator on screen | | | | n/a |
| doc-md-cold | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-md-cold | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 20 | 8 | content taller · small/empty content (heuristic) |
| doc-md-cold | desktop | light | legacy | Loading document | 25 | 1627 | 1602 | content taller |
| doc-md | desktop | dark | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-md | desktop | dark | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 20 | 8 | content taller · small/empty content (heuristic) |
| doc-md | desktop | dark | legacy | Loading document | 28 | 1627 | 1599 | content taller |
| doc-md | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-md | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 20 | 8 | content taller · small/empty content (heuristic) |
| doc-md | desktop | light | legacy | Loading document | 25 | 1627 | 1602 | content taller |
| doc-md | phone | dark | none | no indicator on screen | | | | n/a |
| doc-md | phone | light | none | no indicator on screen | | | | n/a |
| doc-mention-chips | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-mention-chips | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 28 | 16 | content taller · small/empty content (heuristic) |
| doc-mention-chips | desktop | light | legacy | Loading document | 25 | 80 | 55 | content taller |
| doc-mention-chips | phone | light | none | no indicator on screen | | | | n/a |
| doc-pdf | desktop | dark | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-pdf | desktop | dark | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 28 | 16 | content taller · small/empty content (heuristic) |
| doc-pdf | desktop | dark | legacy | Loading PDF | 26 | 36 | 10 | content taller · small/empty content (heuristic) |
| doc-pdf | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-pdf | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 28 | 16 | content taller · small/empty content (heuristic) |
| doc-pdf | desktop | light | legacy | Loading PDF | 27 | 36 | 9 | content taller · small/empty content (heuristic) |
| doc-pdf | phone | dark | none | no indicator on screen | | | | n/a |
| doc-pdf | phone | light | none | no indicator on screen | | | | n/a |
| doc-pptx | desktop | light | none | no indicator on screen | | | | n/a |
| doc-pptx | phone | light | none | no indicator on screen | | | | n/a |
| doc-psd | desktop | light | none | no indicator on screen | | | | n/a |
| doc-psd | phone | light | none | no indicator on screen | | | | n/a |
| doc-spreadsheet | desktop | light | none | no indicator on screen | | | | n/a |
| doc-spreadsheet | phone | light | none | no indicator on screen | | | | n/a |
| doc-unknown-zip | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-unknown-zip | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 20 | 8 | content taller · small/empty content (heuristic) |
| doc-unknown-zip | desktop | light | legacy | Loading file | 24 | 108 | 84 | content taller |
| doc-unknown-zip | phone | light | none | no indicator on screen | | | | n/a |
| doc-video | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| doc-video | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 28 | 16 | content taller · small/empty content (heuristic) |
| doc-video | desktop | light | legacy | Loading video | 25 | 299 | 274 | content taller |
| doc-video | phone | light | none | no indicator on screen | | | | n/a |
| doc-write-docx | desktop | light | none | no indicator on screen | | | | n/a |
| doc-write-docx | phone | light | none | no indicator on screen | | | | n/a |
| doc-xlsx | desktop | light | none | no indicator on screen | | | | n/a |
| doc-xlsx | phone | light | none | no indicator on screen | | | | n/a |
| drive | desktop | light | legacy | Loading more… | 793 | 793 | 0 | ok |
| drive | phone | light | legacy | Loading more… | 412 | 56 | -356 | content shorter · small/empty content (heuristic) |
| email-list | desktop | dark | legacy | Loading email | 25 | 192 | 167 | content taller |
| email-list | desktop | light | legacy | Loading email | 25 | 192 | 167 | content taller |
| email-list | phone | dark | legacy | Loading email | 22 | 72 | 50 | content taller |
| email-list | phone | light | legacy | Loading email | 25 | 72 | 47 | content taller |
| file-detail-panel | desktop | light | legacy | Loading… | 1319 |  |  | still loading · skeleton taller than viewport |
| file-detail-panel | desktop | light | legacy | Loading… | 1319 |  |  | still loading · skeleton taller than viewport |
| file-detail-panel | desktop | light | legacy | skeleton-shimmer rounded-full bg-skeleto | 8 | 26 | 18 | content taller · small/empty content (heuristic) |
| folders | desktop | light | none | no indicator on screen | | | | n/a |
| folders | phone | light | none | no indicator on screen | | | | n/a |
| for-you | desktop | light | legacy | Loading your suggestions | 280 | 158 | -122 | content shorter |
| for-you | phone | light | none | no indicator on screen | | | | n/a |
| form-respond | desktop | light | legacy | Loading form | 496 | 684 | 188 | content taller |
| form-respond | phone | light | legacy | Loading form | 496 | 640 | 144 | content taller |
| form | desktop | light | none | no indicator on screen | | | | n/a |
| form | phone | light | none | no indicator on screen | | | | n/a |
| home | desktop | dark | legacy | Home | 572 | 572 | 0 | ok |
| home | desktop | light | legacy | Home | 572 | 572 | 0 | ok |
| home | phone | dark | legacy | Home | 844 | 844 | 0 | ok |
| home | phone | light | legacy | Home | 844 | 844 | 0 | ok |
| login | desktop | light | none | no indicator on screen | | | | n/a |
| login | phone | light | none | no indicator on screen | | | | n/a |
| notifications | desktop | light | legacy | Loading notifications | 433 | 802 | 369 | content taller |
| notifications | phone | light | legacy | Loading notifications | 523 | 844 | 321 | content taller |
| passwords | desktop | light | none | no indicator on screen | | | | n/a |
| passwords | phone | light | none | no indicator on screen | | | | n/a |
| project | desktop | light | none | no indicator on screen | | | | n/a |
| project | phone | light | none | no indicator on screen | | | | n/a |
| projects | desktop | light | none | no indicator on screen | | | | n/a |
| projects | phone | light | none | no indicator on screen | | | | n/a |
| recent | desktop | light | none | no indicator on screen | | | | n/a |
| recent | phone | light | none | no indicator on screen | | | | n/a |
| reviews | desktop | light | legacy | Loading reviews | 24 | 260 | 236 | content taller |
| reviews | phone | light | legacy | Loading reviews | 28 | 678 | 650 | content taller |
| route-switch-channels | desktop | light | legacy | Loading more conversations | 96 | 62 | -34 | content shorter |
| route-switch-channels | phone | light | none | no indicator on screen | | | | n/a |
| routines | desktop | light | legacy | Conversations | 613 | 613 | 0 | ok |
| routines | phone | light | none | no indicator on screen | | | | n/a |
| scheduling | desktop | light | none | no indicator on screen | | | | n/a |
| scheduling | phone | light | none | no indicator on screen | | | | n/a |
| search-query | desktop | light | none | no indicator on screen | | | | n/a |
| search-query | phone | light | none | no indicator on screen | | | | n/a |
| search | desktop | light | none | no indicator on screen | | | | n/a |
| search | phone | light | none | no indicator on screen | | | | n/a |
| settings-account | desktop | light | none | no indicator on screen | | | | n/a |
| settings-agents | desktop | light | none | no indicator on screen | | | | n/a |
| settings-api-keys | desktop | light | none | no indicator on screen | | | | n/a |
| settings-appearance | desktop | light | none | no indicator on screen | | | | n/a |
| settings-billing | desktop | light | none | no indicator on screen | | | | n/a |
| settings-computers | desktop | light | none | no indicator on screen | | | | n/a |
| settings-crm | desktop | light | none | no indicator on screen | | | | n/a |
| settings-integrations | desktop | light | none | no indicator on screen | | | | n/a |
| settings-notifications | desktop | light | none | no indicator on screen | | | | n/a |
| settings-team | desktop | light | none | no indicator on screen | | | | n/a |
| settings | phone | light | none | no indicator on screen | | | | n/a |
| share-modal | desktop | light | legacy | Loading people with access | 44 | 62 | 18 | content taller |
| share-modal | desktop | light | legacy | Loading link sharing | 84 | 136 | 52 | content taller |
| share-modal | phone | light | none | no indicator on screen | | | | n/a |
| shell-first-load-auth-held | desktop | light | legacy | Loading Home | 300 | 32 | -268 | content shorter · small/empty content (heuristic) |
| shell-first-load-auth-held | phone | light | legacy | Loading Home | 556 | 40 | -516 | content shorter · small/empty content (heuristic) |
| shell-first-load | desktop | dark | legacy | Home | 786 | 572 | -214 | content shorter · full-pane (heuristic) |
| shell-first-load | desktop | light | legacy | Home | 786 | 572 | -214 | content shorter · full-pane (heuristic) |
| shell-first-load | phone | dark | legacy | Home | 844 | 844 | 0 | ok |
| shell-first-load | phone | light | legacy | Home | 844 | 844 | 0 | ok |
| side-panel | desktop | light | none | no indicator on screen | | | | n/a |
| signup | desktop | light | none | no indicator on screen | | | | n/a |
| signup | phone | light | none | no indicator on screen | | | | n/a |
| support-channel | desktop | light | legacy | Loading conversation | 838 | 838 | 0 | ok |
| support-channel | phone | light | legacy | Loading conversation | 844 | 844 | 0 | ok |
| task | desktop | light | legacy | skeleton-shimmer size-4 shrink-0 rounded | 16 | 16 | 0 | ok |
| task | desktop | light | legacy | skeleton-shimmer h-3 w-24 rounded-full b | 12 | 20 | 8 | content taller · small/empty content (heuristic) |
| task | desktop | light | legacy | Loading task | 27 | 80 | 53 | content taller |
| task | phone | light | none | no indicator on screen | | | | n/a |
| tasks | desktop | dark | legacy | size-5 animate-spin | 25 | 27 | 2 | ok |
| tasks | desktop | light | legacy | size-5 animate-spin | 27 | 27 | 0 | ok |
| tasks | phone | dark | legacy | size-5 animate-spin | 22 | 36 | 14 | content taller · small/empty content (heuristic) |
| tasks | phone | light | legacy | size-5 animate-spin | 27 | 36 | 9 | content taller · small/empty content (heuristic) |
| time | desktop | light | none | no indicator on screen | | | | n/a |
| time | phone | light | none | no indicator on screen | | | | n/a |

## after

150 captures, 232 indicators (179 Skeleton.Root), 232 measurable, 132 within ±10%.

| surface | viewport | theme | indicator | label | skeleton h | content h | Δ | verdict |
| --- | --- | --- | --- | --- | ---: | ---: | ---: | --- |
| activity | desktop | light | Skeleton.Root | Loading activity overview | 228 | 33 | -195 | content shorter · small/empty content (heuristic) |
| activity | desktop | light | Skeleton.Root | Loading activity | 240 | 36 | -204 | content shorter · small/empty content (heuristic) |
| activity | phone | light | Skeleton.Root | Loading activity overview | 236 | 33 | -203 | content shorter · small/empty content (heuristic) |
| activity | phone | light | Skeleton.Root | Loading activity | 264 | 36 | -228 | content shorter · small/empty content (heuristic) |
| agent-setup | desktop | light | none | no indicator on screen | | | | n/a |
| agent-setup | phone | light | none | no indicator on screen | | | | n/a |
| agents-archive | desktop | light | legacy | Conversations | 613 | 613 | 0 | ok |
| agents-archive | desktop | light | Skeleton.Root | Loading conversations | 96 | 84 | -12 | content shorter |
| agents-archive | phone | light | Skeleton.Root | Loading conversations | 132 | 618 | 486 | content taller |
| agents | desktop | light | legacy | Conversations | 613 | 613 | 0 | ok |
| agents | phone | light | Skeleton.Root | Loading conversations | 132 | 476 | 344 | content taller |
| calendar-day | desktop | light | Skeleton.Root | Loading tasks | 168 | 194 | 26 | content taller |
| calendar-day | desktop | light | Skeleton.Root | Loading booking links… | 66 | 66 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-day | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-month | desktop | light | Skeleton.Root | Loading tasks | 168 | 194 | 26 | content taller |
| calendar-month | desktop | light | Skeleton.Root | Loading booking links… | 66 | 66 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-month | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 652 | 652 | 0 | ok |
| calendar-week | desktop | dark | Skeleton.Root | Loading tasks | 168 | 194 | 26 | content taller |
| calendar-week | desktop | dark | Skeleton.Root | Loading booking links… | 66 | 66 | 0 | ok |
| calendar-week | desktop | light | Skeleton.Root | Loading tasks | 168 | 194 | 26 | content taller |
| calendar-week | desktop | light | Skeleton.Root | Loading booking links… | 66 | 66 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | dark | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| calendar-week | phone | light | legacy | relative size-full min-w-0 min-h-0 phone | 644 | 644 | 0 | ok |
| channel-cold | desktop | light | Skeleton.Root | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel-cold | desktop | light | Skeleton.Root | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel-cold | desktop | light | Skeleton.Root | Loading conversation | 838 | 66 | -772 | content shorter · full-pane (heuristic) |
| channel-dm | desktop | light | Skeleton.Root | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel-dm | desktop | light | Skeleton.Root | Loading conversation | 838 | 838 | 0 | ok |
| channel-dm | phone | light | Skeleton.Root | Loading conversation | 844 | 844 | 0 | ok |
| channel-thread | desktop | light | Skeleton.Root | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel-thread | desktop | light | Skeleton.Root | Loading conversation | 838 | 838 | 0 | ok |
| channel-thread | phone | light | Skeleton.Root | Loading conversation | 844 | 844 | 0 | ok |
| channel | desktop | dark | Skeleton.Root | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel | desktop | dark | Skeleton.Root | Loading conversation | 838 | 838 | 0 | ok |
| channel | desktop | light | Skeleton.Root | Loading more conversations | 96 | 62 | -34 | content shorter |
| channel | desktop | light | Skeleton.Root | Loading conversation | 838 | 838 | 0 | ok |
| channel | phone | dark | Skeleton.Root | Loading conversation | 844 | 844 | 0 | ok |
| channel | phone | light | Skeleton.Root | Loading conversation | 844 | 844 | 0 | ok |
| channels-list | desktop | dark | Skeleton.Root | Loading more conversations | 96 | 62 | -34 | content shorter |
| channels-list | desktop | light | Skeleton.Root | Loading more conversations | 96 | 62 | -34 | content shorter |
| channels-list | phone | dark | none | no indicator on screen | | | | n/a |
| channels-list | phone | light | none | no indicator on screen | | | | n/a |
| crm-companies | desktop | light | Skeleton.Root | Loading CRM list | 248 | 838 | 590 | content taller |
| crm-companies | phone | light | Skeleton.Root | Loading CRM list | 272 | 728 | 456 | content taller |
| database-board | desktop | light | Skeleton.Root | Loading board | 732 | 772 | 40 | ok |
| database-board | phone | light | Skeleton.Root | Loading board | 527 | 571 | 44 | ok |
| database-cold | desktop | light | Skeleton.Root | Loading database | 360 | 44 | -316 | content shorter · small/empty content (heuristic) |
| database-table | desktop | dark | Skeleton.Root | Loading database | 360 | 44 | -316 | content shorter · small/empty content (heuristic) |
| database-table | desktop | light | Skeleton.Root | Loading database | 360 | 44 | -316 | content shorter · small/empty content (heuristic) |
| database-table | phone | dark | Skeleton.Root | Loading database | 360 | 45 | -315 | content shorter · small/empty content (heuristic) |
| database-table | phone | light | Skeleton.Root | Loading database | 360 | 45 | -315 | content shorter · small/empty content (heuristic) |
| doc-ai | desktop | light | Skeleton.Root | Opening Illustrator file | 838 | 838 | 0 | ok |
| doc-ai | phone | light | Skeleton.Root | Opening Illustrator file | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-canvas | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-canvas | desktop | light | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-canvas | desktop | light | Skeleton.Root | Loading canvas | 838 | 838 | 0 | ok |
| doc-canvas | phone | light | Skeleton.Root | Loading canvas | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-code | desktop | dark | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-code | desktop | dark | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-code | desktop | dark | Skeleton.Root | Loading code document | 838 | 838 | 0 | ok |
| doc-code | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-code | desktop | light | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-code | desktop | light | Skeleton.Root | Loading code document | 838 | 838 | 0 | ok |
| doc-code | phone | dark | Skeleton.Root | Loading code | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-code | phone | light | Skeleton.Root | Loading code | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-fig | desktop | light | Skeleton.Root | Opening design | 837 | 837 | 0 | ok |
| doc-fig | phone | light | Skeleton.Root | Opening design | 843 | 45 | -798 | content shorter · full-pane (heuristic) |
| doc-image | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-image | desktop | light | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-image | desktop | light | Skeleton.Root | Loading image | 838 | 838 | 0 | ok |
| doc-image | phone | light | Skeleton.Root | Loading image | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-md-cold | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-md-cold | desktop | light | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-md-cold | desktop | light | Skeleton.Root | Loading document | 838 | 838 | 0 | ok |
| doc-md | desktop | dark | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-md | desktop | dark | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-md | desktop | dark | Skeleton.Root | Loading document | 838 | 838 | 0 | ok |
| doc-md | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-md | desktop | light | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-md | desktop | light | Skeleton.Root | Loading document | 838 | 838 | 0 | ok |
| doc-md | phone | dark | Skeleton.Root | Loading document | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-md | phone | light | Skeleton.Root | Loading document | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-mention-chips | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-mention-chips | desktop | light | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-mention-chips | desktop | light | Skeleton.Root | Loading document | 838 | 838 | 0 | ok |
| doc-mention-chips | phone | light | Skeleton.Root | Loading document | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-pdf | desktop | dark | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-pdf | desktop | dark | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-pdf | desktop | dark | Skeleton.Root | Loading PDF | 838 | 838 | 0 | ok |
| doc-pdf | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-pdf | desktop | light | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-pdf | desktop | light | Skeleton.Root | Loading PDF | 838 | 838 | 0 | ok |
| doc-pdf | phone | dark | Skeleton.Root | Loading PDF | 844 | 482 | -362 | content shorter · full-pane (heuristic) |
| doc-pdf | phone | light | Skeleton.Root | Loading PDF | 844 | 482 | -362 | content shorter · full-pane (heuristic) |
| doc-pptx | desktop | light | Skeleton.Root | Opening presentation | 838 | 32 | -806 | content shorter · full-pane (heuristic) |
| doc-pptx | phone | light | Skeleton.Root | Opening presentation | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-psd | desktop | light | Skeleton.Root | Opening document | 838 | 838 | 0 | ok |
| doc-psd | phone | light | Skeleton.Root | Opening document | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-spreadsheet | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-spreadsheet | desktop | light | legacy | skeleton block shrink-0 rounded-sm size- | 16 | 16 | 0 | ok |
| doc-spreadsheet | desktop | light | legacy | skeleton block h-[0.55lh] w-full rounded | 11 | 20 | 9 | content taller · small/empty content (heuristic) |
| doc-spreadsheet | desktop | light | legacy | skeleton block shrink-0 rounded-full h-7 | 28 | 28 | 0 | ok |
| doc-spreadsheet | desktop | light | legacy | skeleton block shrink-0 rounded-full h-7 | 28 | 28 | 0 | ok |
| doc-spreadsheet | desktop | light | legacy | skeleton block shrink-0 rounded-full h-7 | 28 | 28 | 0 | ok |
| doc-spreadsheet | desktop | light | Skeleton.Root | Opening spreadsheet | 838 | 40 | -798 | content shorter · full-pane (heuristic) |
| doc-spreadsheet | phone | light | legacy | skeleton block shrink-0 rounded-sm size- | 16 | 16 | 0 | ok |
| doc-spreadsheet | phone | light | legacy | skeleton block h-[0.55lh] w-full rounded | 11 | 20 | 9 | content taller · small/empty content (heuristic) |
| doc-spreadsheet | phone | light | Skeleton.Root | Opening spreadsheet | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-unknown-zip | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-unknown-zip | desktop | light | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-unknown-zip | desktop | light | Skeleton.Root | Loading file | 838 | 838 | 0 | ok |
| doc-unknown-zip | phone | light | Skeleton.Root | Loading file | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-video | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-video | desktop | light | Skeleton.Root | Loading location | 28 | 28 | 0 | ok |
| doc-video | desktop | light | Skeleton.Root | Loading video | 838 | 838 | 0 | ok |
| doc-video | phone | light | Skeleton.Root | Loading video | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-write-docx | desktop | light | Skeleton.Root | Loading document | 838 | 838 | 0 | ok |
| doc-write-docx | phone | light | Skeleton.Root | Loading document | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| doc-xlsx | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| doc-xlsx | desktop | light | legacy | skeleton block shrink-0 rounded-sm size- | 16 | 32 | 16 | content taller · small/empty content (heuristic) |
| doc-xlsx | desktop | light | legacy | skeleton block h-[0.55lh] w-full rounded | 11 | 32 | 21 | content taller · small/empty content (heuristic) |
| doc-xlsx | desktop | light | legacy | skeleton block shrink-0 rounded-full h-7 | 28 | 32 | 4 | content taller · small/empty content (heuristic) |
| doc-xlsx | desktop | light | legacy | skeleton block shrink-0 rounded-full h-7 | 28 | 32 | 4 | content taller · small/empty content (heuristic) |
| doc-xlsx | desktop | light | legacy | skeleton block shrink-0 rounded-full h-7 | 28 | 32 | 4 | content taller · small/empty content (heuristic) |
| doc-xlsx | desktop | light | Skeleton.Root | Opening spreadsheet | 838 | 838 | 0 | ok |
| doc-xlsx | phone | light | legacy | skeleton block shrink-0 rounded-sm size- | 16 | 844 | 828 | content taller |
| doc-xlsx | phone | light | legacy | skeleton block h-[0.55lh] w-full rounded | 11 | 844 | 833 | content taller |
| doc-xlsx | phone | light | Skeleton.Root | Opening spreadsheet | 844 | 844 | 0 | ok |
| drive | desktop | light | Skeleton.Root | Loading folders | 128 | 32 | -96 | content shorter · small/empty content (heuristic) |
| drive | desktop | light | Skeleton.Root | Loading files | 793 | 793 | 0 | ok |
| drive | phone | light | Skeleton.Root | Loading files | 412 | 56 | -356 | content shorter · small/empty content (heuristic) |
| email-list | desktop | dark | Skeleton.Root | Loading email | 270 | 40 | -230 | content shorter · small/empty content (heuristic) |
| email-list | desktop | light | Skeleton.Root | Loading email | 270 | 40 | -230 | content shorter · small/empty content (heuristic) |
| email-list | phone | dark | Skeleton.Root | Loading email | 526 | 728 | 202 | content taller |
| email-list | phone | light | Skeleton.Root | Loading email | 526 | 728 | 202 | content taller |
| file-detail-panel | desktop | light | Skeleton.Root | Loading properties | 88 | 26 | -62 | content shorter · small/empty content (heuristic) |
| folders | desktop | light | Skeleton.Root | Loading items | 274 | 20 | -254 | content shorter · small/empty content (heuristic) |
| folders | phone | light | Skeleton.Root | Loading items | 530 | 44 | -486 | content shorter · small/empty content (heuristic) |
| for-you | desktop | light | Skeleton.Root | Loading your suggestions | 280 | 158 | -122 | content shorter |
| for-you | phone | light | none | no indicator on screen | | | | n/a |
| form-respond | desktop | light | Skeleton.Root | Loading form | 496 | 684 | 188 | content taller |
| form-respond | phone | light | Skeleton.Root | Loading form | 496 | 640 | 144 | content taller |
| form | desktop | light | Skeleton.Root | Loading form | 496 | 664 | 168 | content taller |
| form | phone | light | Skeleton.Root | Loading form | 496 | 844 | 348 | content taller |
| home | desktop | dark | legacy | Home | 572 | 572 | 0 | ok |
| home | desktop | light | legacy | Home | 572 | 572 | 0 | ok |
| home | phone | dark | legacy | Home | 844 | 844 | 0 | ok |
| home | phone | light | legacy | Home | 844 | 844 | 0 | ok |
| login | desktop | light | none | no indicator on screen | | | | n/a |
| login | phone | light | none | no indicator on screen | | | | n/a |
| notifications | desktop | light | Skeleton.Root | Loading notifications | 433 | 802 | 369 | content taller |
| notifications | phone | light | Skeleton.Root | Loading notifications | 523 | 844 | 321 | content taller |
| passwords | desktop | light | none | no indicator on screen | | | | n/a |
| passwords | phone | light | none | no indicator on screen | | | | n/a |
| project | desktop | light | Skeleton.Root | Loading folder | 838 | 40 | -798 | content shorter · full-pane (heuristic) |
| project | phone | light | Skeleton.Root | Loading folder | 844 | 53 | -791 | content shorter · full-pane (heuristic) |
| projects | desktop | light | none | no indicator on screen | | | | n/a |
| projects | phone | light | none | no indicator on screen | | | | n/a |
| recent | desktop | light | Skeleton.Root | Loading items | 274 | 226 | -48 | content shorter |
| recent | phone | light | Skeleton.Root | Loading items | 530 | 728 | 198 | content taller |
| reviews | desktop | light | Skeleton.Root | Loading reviews | 838 | 838 | 0 | ok |
| reviews | phone | light | Skeleton.Root | Loading reviews | 678 | 678 | 0 | ok |
| route-switch-channels | desktop | light | Skeleton.Root | Loading more conversations | 96 | 62 | -34 | content shorter |
| route-switch-channels | phone | light | none | no indicator on screen | | | | n/a |
| routines | desktop | light | legacy | Conversations | 613 | 613 | 0 | ok |
| routines | phone | light | none | no indicator on screen | | | | n/a |
| scheduling | desktop | light | none | no indicator on screen | | | | n/a |
| scheduling | phone | light | none | no indicator on screen | | | | n/a |
| search-query | desktop | light | none | no indicator on screen | | | | n/a |
| search-query | phone | light | none | no indicator on screen | | | | n/a |
| search | desktop | light | none | no indicator on screen | | | | n/a |
| search | phone | light | none | no indicator on screen | | | | n/a |
| settings-account | desktop | light | none | no indicator on screen | | | | n/a |
| settings-agents | desktop | light | Skeleton.Root | Loading agent setup | 132 | 136 | 4 | ok |
| settings-agents | desktop | light | Skeleton.Root | Loading repositories | 16 | 60 | 44 | content taller · small/empty content (heuristic) |
| settings-agents | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-agents | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-api-keys | desktop | light | Skeleton.Root | Loading settings | 886 | 886 | 0 | ok |
| settings-appearance | desktop | light | none | no indicator on screen | | | | n/a |
| settings-billing | desktop | light | none | no indicator on screen | | | | n/a |
| settings-computers | desktop | light | none | no indicator on screen | | | | n/a |
| settings-crm | desktop | light | none | no indicator on screen | | | | n/a |
| settings-integrations | desktop | light | none | no indicator on screen | | | | n/a |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-notifications | desktop | light | Skeleton.Root | Loading setting | 20 | 20 | 0 | ok |
| settings-team | desktop | light | none | no indicator on screen | | | | n/a |
| settings | phone | light | none | no indicator on screen | | | | n/a |
| share-modal | desktop | light | Skeleton.Root | Loading people with access | 52 | 62 | 10 | content taller |
| share-modal | desktop | light | Skeleton.Root | Loading link sharing | 88 | 136 | 48 | content taller |
| share-modal | phone | light | none | no indicator on screen | | | | n/a |
| shell-first-load-auth-held | desktop | light | Skeleton.Root | Loading Home | 300 | 32 | -268 | content shorter · small/empty content (heuristic) |
| shell-first-load-auth-held | phone | light | Skeleton.Root | Loading Home | 556 | 40 | -516 | content shorter · small/empty content (heuristic) |
| shell-first-load | desktop | dark | legacy | Home | 572 | 572 | 0 | ok |
| shell-first-load | desktop | light | legacy | Home | 786 | 572 | -214 | content shorter · full-pane (heuristic) |
| shell-first-load | phone | dark | legacy | Home | 844 | 844 | 0 | ok |
| shell-first-load | phone | light | legacy | Home | 844 | 844 | 0 | ok |
| side-panel | desktop | light | none | no indicator on screen | | | | n/a |
| signup | desktop | light | none | no indicator on screen | | | | n/a |
| signup | phone | light | none | no indicator on screen | | | | n/a |
| support-channel | desktop | light | Skeleton.Root | Loading conversation | 838 | 838 | 0 | ok |
| support-channel | phone | light | Skeleton.Root | Loading conversation | 844 | 844 | 0 | ok |
| task | desktop | light | Skeleton.Root | Loading views | 96 | 136 | 40 | content taller |
| task | desktop | light | Skeleton.Root | Loading task | 28 | 28 | 0 | ok |
| task | desktop | light | Skeleton.Root | Loading task | 838 | 838 | 0 | ok |
| task | phone | light | Skeleton.Root | Loading document | 844 | 45 | -799 | content shorter · full-pane (heuristic) |
| tasks | desktop | dark | Skeleton.Root | Loading views | 96 | 136 | 40 | content taller |
| tasks | desktop | dark | Skeleton.Root | Loading tasks | 786 | 826 | 40 | ok |
| tasks | desktop | light | Skeleton.Root | Loading views | 96 | 136 | 40 | content taller |
| tasks | desktop | light | Skeleton.Root | Loading tasks | 786 | 826 | 40 | ok |
| tasks | phone | dark | Skeleton.Root | Loading tasks | 844 | 844 | 0 | ok |
| tasks | phone | light | Skeleton.Root | Loading tasks | 844 | 844 | 0 | ok |
| time | desktop | light | none | no indicator on screen | | | | n/a |
| time | phone | light | none | no indicator on screen | | | | n/a |

