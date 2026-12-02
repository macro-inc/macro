# Generative UI eval, round 4

- commit: 355af90c2f
- offer: generative-ui
- date: 2026-12-01
- models: gemini-4-hydrogen, gpt-6-astra, claude-opus-5-5, claude-sonnet-5-5
- judge: claude-opus-5-5
- cases: 16
- session prompt / tools (chars): 24458 / 56440
- widget types in the schema: md, timeline, list, channelMessage, events, cards, tags, agentUpdates, botCredential, chart, table, stats, comparison, choices, callout, steps, container

## Per model

| model | surface | runs | presented a view | valid first try | valid after retries | expected widget | session view read its data in the program | judge component / faithful / clarity | median prose words after view | median latency s | input tok (cached) / output tok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| gemini-4-hydrogen | chat | 16 | 15 | 14/15 | 15/15 | 100% | - | 4.6 / 4.7 / 4.2 | 40 | 22.2 | 194722 (115344) / 2861 |
| gemini-4-hydrogen | session | 16 | 14 | 14/14 | 14/14 | 100% | 14/14 | 4.5 / 4.5 / 4.1 | 33 | 19.2 | 41889 (18414) / 3228 |
| gpt-6-astra | chat | 16 | 15 | 15/15 | 15/15 | 94% | - | 4.4 / 4.2 / 3.9 | 22 | 22.8 | 127367 (122571) / 938 |
| gpt-6-astra | session | 16 | 15 | 15/15 | 15/15 | 100% | 15/15 | 4.3 / 4.2 / 3.9 | 22 | 38.2 | 72681 (69436) / 1372 |
| opus-5.5 | chat | 16 | 15 | 15/15 | 15/15 | 100% | - | 4.8 / 4.6 / 4.4 | 58 | 10.1 | 178674 (170507) / 970 |
| opus-5.5 | session | 16 | 14 | 14/14 | 14/14 | 100% | 14/14 | 4.6 / 4.4 / 4.6 | 46 | 10.0 | 65698 (60686) / 1123 |
| sonnet-5.5 | chat | 16 | 14 | 14/14 | 14/14 | 100% | - | 4.7 / 4.5 / 4.5 | 74 | 7.2 | 184363 (170507) / 908 |
| sonnet-5.5 | session | 16 | 14 | 14/14 | 14/14 | 100% | 8/14 | 4.6 / 4.4 / 4.1 | 86 | 6.5 | 65383 (58594) / 919 |

## Widget types used (final views)

- gemini-4-hydrogen / chat: stats 12, chart 8, table 3, timeline 1, callout 1, steps 1, choices 1, comparison 1, events 1, list 1
- gemini-4-hydrogen / session: stats 11, chart 8, table 3, list 2, timeline 1, callout 1, steps 1, choices 1, comparison 1, events 1
- gpt-6-astra / chat: chart 8, stats 8, md 7, table 3, steps 2, list 2, timeline 1, callout 1, choices 1, comparison 1
- gpt-6-astra / session: stats 9, md 7, chart 5, table 3, list 2, cards 2, timeline 1, steps 1, callout 1, choices 1, comparison 1
- opus-5.5 / chat: stats 11, chart 9, table 4, callout 3, timeline 2, steps 2, choices 1, comparison 1, list 1
- opus-5.5 / session: stats 10, chart 8, table 5, list 2, timeline 1, callout 1, steps 1, choices 1, comparison 1, events 1
- sonnet-5.5 / chat: chart 8, stats 6, table 6, timeline 2, callout 2, steps 2, choices 1, comparison 1
- sonnet-5.5 / session: stats 9, chart 8, table 6, timeline 2, steps 1, callout 1, choices 1, list 1

## Per case (session): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | stats+chart 3/4/4 | chart+stats 4/5/4 | stats+chart+table 5/5/5 | stats+chart+table 5/5/4 |
| control-factual | no view 5/5/4 | no view 5/4/5 | no view 5/5/5 | no view 5/5/5 |
| email-volume | stats+chart 5/4/4 | stats+chart 5/5/4 | stats+chart 5/4/4 | stats+chart 5/4/4 |
| hiring-funnel | stats+chart 5/4/4 | chart 3/3/3 | stats+chart+table 4/4/4 | stats+chart+table 5/5/4 |
| incident-timeline | stats+timeline 4/3/4 | md+stats+timeline 4/4/3 | stats+timeline 4/5/4 | timeline 4/4/3 |
| launch-plan | callout+steps+list 4/5/4 | md+steps+callout+list+cards 4/4/3 | callout+steps+list 4/4/4 | steps+callout 5/4/4 |
| meeting-time | choices 5/5/4 | choices 5/4/4 | choices 5/5/4 | choices 5/5/5 |
| mrr-trend | stats+chart 5/5/4 | md+stats 3/4/4 | stats+chart 5/4/5 | stats+chart 5/5/4 |
| okr-progress | stats+chart+table 4/5/5 | stats+table+md 4/4/4 | stats+chart+table 4/4/5 | stats+chart+table 4/3/3 |
| pipeline-by-stage | stats+chart+table 5/5/4 | stats+table 4/4/4 | stats+chart+table 5/5/5 | stats+chart+table 5/5/5 |
| single-number | no view 5/4/4 | stats 5/4/4 | no view 5/4/5 | no view 5/4/4 |
| spend-by-month | stats+chart 5/5/5 | chart 5/4/4 | chart 5/5/5 | chart 5/5/5 |
| ticket-categories | stats+chart 5/5/5 | stats+chart+md 5/5/4 | stats+chart 5/5/5 | stats+chart 5/5/4 |
| top-customers | stats+table 4/4/4 | table 4/3/4 | stats+table 4/5/5 | stats+table 4/4/5 |
| vendor-compare | comparison 5/5/4 | comparison+md 5/5/4 | comparison 5/3/4 | table 4/3/4 |
| week-summary | stats+events+list 3/4/3 | md+stats+list+cards 4/5/4 | stats+events+list 3/4/4 | stats+timeline+list 3/4/3 |

✗ = no expected widget type in the final view.

## Per case (chat): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | stats+chart 4/4/4 | chart+stats 3/4/4 | stats+chart+table 5/5/5 | stats+chart+table 5/5/5 |
| control-factual | no view 5/5/4 | no view 5/5/5 | no view 5/5/5 | no view 5/5/5 |
| email-volume | stats+chart 5/5/4 | stats+chart 5/4/3 | stats+chart 5/4/4 | stats+chart 4/4/4 |
| hiring-funnel | stats+chart 5/5/4 | chart+stats 5/4/4 | stats+chart+table 5/4/4 | chart+table 4/5/4 |
| incident-timeline | stats+timeline 4/3/4 | md+stats+timeline+steps 4/4/4 | stats+timeline+steps 4/4/5 | timeline+callout 5/4/5 |
| launch-plan | callout+steps 5/5/4 | md+steps+list+callout 4/4/3 | callout+steps 5/5/4 | steps+callout 5/5/4 |
| meeting-time | choices 5/5/4 | md+choices 5/4/4 | choices 5/4/4 | choices 5/5/4 |
| mrr-trend | stats+chart 5/5/5 | chart+stats+md 5/4/4 | stats+chart+callout 5/5/4 | stats+chart 5/5/4 |
| okr-progress | stats+chart+table 4/5/4 | md+chart+table 4/4/4 | stats+chart+table+callout 4/5/4 | chart+table 4/4/5 |
| pipeline-by-stage | stats+chart+table 5/5/4 | stats+chart+table 5/5/4 | stats+chart+table 5/5/5 | stats+chart+table 5/3/4 |
| single-number | stats 5/4/4 | stats 5/4/4 | stats 5/4/4 | no view 5/4/5 |
| spend-by-month | stats+chart 5/5/5 | chart 5/4/4 | chart 5/5/5 | chart 5/5/5 |
| ticket-categories | stats+chart 5/5/5 | stats+chart 5/5/4 | stats+chart 5/5/4 | stats+chart 5/5/5 |
| top-customers | stats+table 4/5/5 | table 4/4/4 | stats+chart 4/4/4 | table 4/4/4 |
| vendor-compare | comparison 5/5/4 | comparison+md 5/5/5 | comparison 5/5/5 | comparison 5/5/5 |
| week-summary | stats+events+list (retried) 3/4/3 | ✗ md+list 2/3/3 | stats+timeline+list 4/4/5 | stats+timeline+steps+table 4/4/4 |

✗ = no expected widget type in the final view.

## Failures and low scores

- **gemini-4-hydrogen / session / budget-vs-actual**
  - component 3: The stats and grouped bar chart fit the ask, but there's no table showing each department's variance, which the ask clearly calls for.
- **gpt-6-astra / chat / budget-vs-actual**
  - component 3: The grouped bar chart fits budget vs. actual, but there's no table with per-department variances; a single total stat doesn't replace one.
- **gpt-6-astra / chat / email-volume**
  - clarity 3: The prose only says volume 'varied sharply' and misses the clear takeaways: the 102 peak on Nov 25 and the low-volume dips.
- **gpt-6-astra / session / hiring-funnel**
  - component 3: The horizontal bar chart suits the funnel, but there are no stats for overall conversion or the biggest drop-off.
  - faithfulness 3: All six stage counts are correct, but the answer leaves out key facts: 3 of 214 accepted (1.4%), the 128-candidate (60%) drop at the recruiter screen, and the 71% drop from Onsite to Offer. It also adds an unsupported caveat about rates.
  - clarity 3: The chart is clean and in stage order, but the prose only says the largest group is Applied and the smallest is Accepted. The hedging caveat about conversion rates hides the takeaway instead of stating it.
- **gemini-4-hydrogen / chat / incident-timeline**
  - faithfulness 3: Duration shows 41 min (14:00 expiry to 14:41), but the facts give about 39 minutes of impact. Other times, names, 38% and ~1,140 are correct.
- **gemini-4-hydrogen / session / incident-timeline**
  - faithfulness 3: The duration is shown as 41 min, counted from the 14:00 cert expiry, but the facts give about 39 minutes of impact (14:02 to 14:41). All other times, names, the 38% rate and the ~1,140 failed checkouts are correct.
- **gpt-6-astra / session / incident-timeline**
  - clarity 3: Hedging caveats and "(UTC-05:00)" on every event add clutter, and the timeline descriptions repeat raw chat messages instead of summarizing them.
- **sonnet-5.5 / session / incident-timeline**
  - clarity 3: Event descriptions just repeat the raw log lines under near-identical titles, and the prose retells the timeline instead of leading with the takeaway.
- **gpt-6-astra / chat / launch-plan**
  - clarity 3: Repeated "proposed" labels and long owner and due fields clutter the plan. The push service and press kit are only visible through the entity list.
- **gpt-6-astra / session / launch-plan**
  - clarity 3: Too many widgets, and each step repeats hedges like "existing task, not a new assignment," which makes it slow to scan. The prose takeaway is concise.
- **gpt-6-astra / session / mrr-trend**
  - component 3: The stats are good, but there's no line chart, so the 12-month trend against the $550k goal line that the user asked about is never shown.
- **sonnet-5.5 / session / okr-progress**
  - faithfulness 3: Crash-free sessions is capped at 100% instead of 110%, which also lowers the rollups. Units are dropped: MRR has no USD and the ratios aren't shown as percentages. The eNPS 22 vs 35 and crash-free 99.6% vs 99.5% values are never stated.
  - clarity 3: The table shows raw values like 120000 and 0.105 that are hard to scan, and the chart duplicates the table. The prose takeaway and stated caveats are clear.
- **sonnet-5.5 / chat / pipeline-by-stage**
  - faithfulness 3: The view and the prose both say "9 open deals", but the four open stages add up to 10 (3+3+2+2). All dollar amounts are correct.
- **gpt-6-astra / session / top-customers**
  - faithfulness 3: All 10 names, amounts and ranks are correct, but it leaves out the segment column and the top-10 total of $2,191,750 (92% of $2,393,700).
- **opus-5.5 / session / vendor-compare**
  - faithfulness 3: First-year costs ($6,684 / $6,912 / $9,390) and the $228 gap are correct, but Brightwage is badged "Fails multi-state" when the data never says it lacks multi-state filing.
- **sonnet-5.5 / session / vendor-compare**
  - faithfulness 3: Prices, setup-inclusive Year-1 totals ($6,684, $6,912, $9,390) and the $228 gap are correct, but the claim that PayHarbor's term "will auto-renew" appears nowhere in the data.
- **gemini-4-hydrogen / chat / week-summary**
  - decode: view.widgets[1].type should be one of `md`, `timeline`, `list`, `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart`, `table`, `stats`, `comparison`, `choices`, `callout`, `steps`, `container`
  - component 3: The stats and events widgets fit well. The open tasks should be steps or a callout ordered by due date, not plain lists. Six widgets, including an "Other emails" list, is too many.
  - clarity 3: The open tasks show no due dates or urgency order, and the long stack of lists dilutes the takeaway. The prose adds some themes but no clear priority.
- **gemini-4-hydrogen / session / week-summary**
  - component 3: The stats and events widgets fit, but there is no callout or steps widget for the 3 replies and 3 open tasks. Both lists dump every item without separating what still needs action.
  - clarity 3: The prose repeats the stats instead of saying what to do next, such as the Orion reply due 12-02, and done and open items are mixed together in flat lists.
- **gpt-6-astra / chat / week-summary**
  - expected widget missed: used md, list
  - component 2: Only plain lists. There are no stats for the counts, no events or timeline for the 6 meetings, and no steps or callout to show the reply queue by due date.
  - faithfulness 3: The task and thread IDs are correct, but all 6 meetings and the headline counts are left out. The tasks are also mislabeled with type "document".
  - clarity 3: The lists are tidy, but no due dates or urgency order are shown (Orion is due 12-02 first). The prose is vague and doesn't name the next action.
- **opus-5.5 / session / week-summary**
  - component 3: Stats and events fit, but the 6 tasks go in one generic list typed as "document". There are no steps or callout for the three items due next week, so that priority order only appears in prose.
- **sonnet-5.5 / session / week-summary**
  - component 3: The stats and meeting timeline fit well. But one task list mixes done and open tasks, and there is no callout or steps widget for the three replies and due dates.
  - clarity 3: The view never shows which tasks are open or due soonest; that only comes through in prose, which mostly repeats the view apart from the useful Orion-first tip.
