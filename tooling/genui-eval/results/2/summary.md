# Generative UI eval, round 2

- commit: 81d36a10c4
- offer: generative-ui
- date: 2026-12-01
- models: gemini-4-hydrogen, gpt-6-astra, claude-opus-5-5, claude-sonnet-5-5
- judge: claude-opus-5-5
- cases: 16
- session prompt / tools (chars): 24257 / 54707
- widget types in the schema: md, timeline, list, channelMessage, events, cards, tags, agentUpdates, botCredential, chart, table, stats, comparison, choices, callout, steps, container

## Per model

| model | surface | runs | presented a view | valid first try | valid after retries | expected widget | session view read its data in the program | judge component / faithful / clarity | median prose words after view | median latency s | input tok (cached) / output tok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| gemini-4-hydrogen | chat | 16 | 15 | 14/15 | 15/15 | 100% | - | 4.7 / 4.3 / 4.4 | 30 | 23.6 | 208319 (128898) / 3102 |
| gemini-4-hydrogen | session | 16 | 14 | 14/14 | 14/14 | 100% | 14/14 | 4.6 / 4.4 / 4.2 | 22 | 20.2 | 42127 (19216) / 3041 |
| gpt-6-astra | chat | 16 | 15 | 15/15 | 15/15 | 100% | - | 4.3 / 3.9 / 3.8 | 16 | 24.5 | 116566 (111876) / 869 |
| gpt-6-astra | session | 16 | 15 | 15/15 | 15/15 | 100% | 15/15 | 4.5 / 4.1 / 3.9 | 24 | 25.6 | 72150 (69008) / 1292 |
| opus-5.5 | chat | 16 | 14 | 13/14 | 14/14 | 100% | - | 4.6 / 4.6 / 4.3 | 67 | 8.6 | 183473 (175090) / 1012 |
| opus-5.5 | session | 16 | 11 | 11/11 | 11/11 | 81% | 11/11 | 4.3 / 4.4 / 4.4 | 46 | 10.5 | 57811 (53415) / 977 |
| sonnet-5.5 | chat | 16 | 12 | 11/12 | 12/12 | 88% | - | 4.6 / 4.6 / 4.3 | 65 | 6.7 | 166026 (158146) / 916 |
| sonnet-5.5 | session | 16 | 10 | 10/10 | 10/10 | 75% | 6/10 | 3.9 / 4.6 / 4.2 | 85 | 7.1 | 62081 (55470) / 920 |

## Widget types used (final views)

- gemini-4-hydrogen / chat: stats 12, chart 8, table 3, timeline 1, callout 1, steps 1, choices 1, comparison 1, events 1, list 1
- gemini-4-hydrogen / session: stats 11, chart 7, table 3, timeline 1, callout 1, steps 1, choices 1, comparison 1, events 1, list 1
- gpt-6-astra / chat: md 7, chart 6, stats 5, table 3, list 2, timeline 1, steps 1, callout 1, choices 1, comparison 1, events 1
- gpt-6-astra / session: stats 9, chart 6, md 5, table 3, timeline 1, steps 1, callout 1, choices 1, comparison 1, cards 1, list 1, events 1
- opus-5.5 / chat: chart 9, stats 8, steps 3, table 2, timeline 2, callout 2, choices 1, comparison 1
- opus-5.5 / session: stats 8, chart 7, table 4, callout 1, steps 1, comparison 1
- sonnet-5.5 / chat: stats 9, chart 8, table 6, steps 2, callout 1, choices 1, events 1, list 1
- sonnet-5.5 / session: stats 7, chart 7, table 6, choices 1

## Per case (session): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | stats+chart 4/4/4 | chart+stats 4/4/4 | stats+chart+table 5/5/4 | stats+chart+table 5/5/4 |
| control-factual | no view 5/5/4 | no view 5/5/5 | no view 5/5/5 | no view 5/5/5 |
| email-volume | stats+chart 5/4/4 | stats+chart 5/4/3 | stats+chart 4/3/4 | stats+chart 5/4/4 |
| hiring-funnel | stats+chart 5/4/4 | chart 3/3/3 | stats+chart 5/4/4 | stats+chart+table 4/5/4 |
| incident-timeline | stats+timeline 4/5/3 | md+stats+timeline 4/4/4 | ✗ no view 2/5/4 | ✗ no view 2/4/4 |
| launch-plan | callout+steps 5/4/4 | md+steps+callout 5/5/4 | callout+steps 5/4/4 | ✗ no view 2/4/4 |
| meeting-time | choices 5/5/4 | choices 5/4/4 | ✗ no view 2/5/4 | choices 5/5/4 |
| mrr-trend | stats+chart 5/4/5 | chart+stats+md 5/4/4 | stats+chart 5/5/4 | stats+chart 5/5/4 |
| okr-progress | stats+table 4/4/4 | stats+table 4/3/4 | stats+table 4/4/5 | stats+chart+table 3/3/4 |
| pipeline-by-stage | stats+chart+table 5/4/4 | stats+table 4/3/3 | stats+chart+table 5/3/4 | stats+chart+table 5/5/4 |
| single-number | no view 5/4/4 | stats 5/3/4 | no view 5/5/5 | no view 5/5/5 |
| spend-by-month | stats+chart 5/5/5 | chart 5/4/4 | chart 5/5/4 | stats+chart 5/5/5 |
| ticket-categories | stats+chart 5/5/4 | stats+chart 5/5/4 | stats+chart 5/5/5 | ✗ no view 2/5/4 |
| top-customers | stats+table 4/5/5 | table 4/4/4 | stats+table 4/5/5 | table 4/3/3 |
| vendor-compare | comparison 5/4/5 | comparison+md 5/5/4 | comparison 5/2/5 | table 4/5/5 |
| week-summary | stats+events+list 3/4/4 | md+stats+cards+list+events 4/5/4 | ✗ no view 2/5/4 | ✗ no view 2/5/4 |

✗ = no expected widget type in the final view.

## Per case (chat): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | stats+chart 4/5/4 | chart+stats 4/4/3 | stats+chart 4/5/4 | stats+chart+table 5/5/4 |
| control-factual | no view 5/5/4 | no view 5/4/5 | no view 5/5/5 | no view 5/5/5 |
| email-volume | stats+chart 5/4/4 | stats+chart 5/4/3 | stats+chart 5/4/4 | stats+chart+table 5/4/4 |
| hiring-funnel | stats+chart 5/2/3 | chart 4/4/4 | chart+table+stats 5/4/4 | stats+chart+table 4/4/4 |
| incident-timeline | stats+timeline 4/3/4 | md+timeline 4/4/4 | stats+timeline+steps 4/5/4 | ✗ no view 3/5/4 |
| launch-plan | callout+steps 5/4/5 | md+steps+callout+list 4/4/3 | callout+steps 5/5/4 | steps+callout 5/5/4 |
| meeting-time | choices 5/5/4 | md+choices 5/4/4 | choices 5/4/4 | choices 5/4/4 |
| mrr-trend | stats+chart 5/4/5 | chart+stats 5/4/4 | stats+chart 5/4/5 | stats+chart 5/5/4 |
| okr-progress | stats+chart+table 4/5/5 | md+table 3/5/4 | stats+chart+callout 4/4/4 | chart+table+stats (retried) 4/5/4 |
| pipeline-by-stage | stats+chart+table 5/5/5 | stats+table 4/2/3 | stats+chart+table (retried) 5/5/4 | stats+chart+table 5/5/4 |
| single-number | stats 5/3/4 | stats 5/4/4 | no view 5/5/4 | no view 5/4/5 |
| spend-by-month | stats+chart 5/5/5 | chart+md 5/4/4 | chart 5/5/5 | chart+stats 5/4/5 |
| ticket-categories | stats+chart 5/5/5 | chart 4/4/4 | chart 4/5/4 | stats+chart 5/5/5 |
| top-customers | stats+table 4/5/5 | table 4/3/3 | chart 4/4/4 | table 4/4/4 |
| vendor-compare | comparison 5/5/4 | comparison+md 5/4/5 | comparison 5/5/5 | ✗ no view 3/5/4 |
| week-summary | stats+events+list (retried) 4/4/4 | md+list+events 3/4/4 | stats+timeline+steps 4/4/4 | stats+events+steps+list 5/4/5 |

✗ = no expected widget type in the final view.

## Failures and low scores

- **gpt-6-astra / chat / budget-vs-actual**
  - clarity 3: Over/under amounts per department are never shown, raw numbers lack $ signs, and the prose names Marketing without its +18.7% or dollar figure.
- **gpt-6-astra / chat / email-volume**
  - clarity 3: The prose is vague: it never names the 102-email peak on Nov 25 or the low weekends. Full ISO date labels also clutter the axis.
- **gpt-6-astra / session / email-volume**
  - clarity 3: The prose and chart summary are vague ("varies sharply") and miss the main takeaways: the weekly weekend dip and the Nov 25 peak. The full ISO date labels also crowd the chart axis.
- **opus-5.5 / session / email-volume**
  - faithfulness 3: The received counts, the 1,053 total, the ~50/day average and the Nov 25 peak are right, but sent mail (211) is dropped and the 'volume is climbing' claim isn't backed by the data.
- **gemini-4-hydrogen / chat / hiring-funnel**
  - faithfulness 2: Chart and stats values are correct, but the prose wrongly calls Technical screen→Onsite (59%) the sharpest drop. The steepest drop is Onsite→Offer (71%), and the most candidates are lost at Applied→Recruiter screen.
  - clarity 3: The view is clean and well labeled, but the prose gives a misleading takeaway and never mentions the 128 candidates lost at the first stage.
- **gpt-6-astra / session / hiring-funnel**
  - component 3: The horizontal bar chart suits the stage counts, but there are no stats for the overall 1.4% conversion or the biggest drop-offs.
  - faithfulness 3: All six stage counts are correct and in order, but the answer leaves out the required facts (3 of 214 = 1.4%, the 128-candidate 60% drop, the 71% drop from Onsite to Offer).
  - clarity 3: The chart is cleanly labeled, but the prose only hedges about conversion rates and gives no takeaway on where candidates are lost.
- **gemini-4-hydrogen / chat / incident-timeline**
  - faithfulness 3: Duration is given as 41 min (2:00–2:41) instead of the stated ~39 minutes of impact (2:02–2:41). The other times, names and counts are correct.
- **gemini-4-hydrogen / session / incident-timeline**
  - clarity 3: Timeline titles are raw chat messages ("Declaring SEV1, I am IC…") rather than short event labels, which adds clutter.
- **opus-5.5 / session / incident-timeline**
  - expected widget missed: used no view
  - component 2: There is no view. A sequence of timestamped events needs a timeline widget, and the cause and follow-up would suit a callout. Here everything is a markdown list.
- **sonnet-5.5 / chat / incident-timeline**
  - expected widget missed: used no view
  - component 3: There is no timeline widget or callout. The markdown bullet list works, but a timeline for the events and a callout for impact and follow-up would fit this ask better.
- **sonnet-5.5 / session / incident-timeline**
  - expected widget missed: used no view
  - component 2: No view: the event sequence is written as a markdown list where a timeline widget fits, and there's no callout for cause, impact and follow-up.
- **gpt-6-astra / chat / launch-plan**
  - clarity 3: The core is clear, but three steps blocks, a callout and a duplicate list make it long and cluttered for a busy reader.
- **sonnet-5.5 / session / launch-plan**
  - expected widget missed: used no view
  - component 2: A launch plan with owners and statuses calls for a steps view; the answer has none and uses only markdown headers and lists.
- **opus-5.5 / session / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one of three slots, which calls for a choices widget. The answer gives a bulleted list and asks for a typed reply instead.
- **gpt-6-astra / chat / okr-progress**
  - component 3: The table fits the KR breakdown. There are no headline stats (overall progress, the KR that beat target, the KR furthest behind) and no steps for the next actions the prose suggests.
- **gpt-6-astra / session / okr-progress**
  - faithfulness 3: Crash-free sessions shows 100% instead of 110% (the cap is disclosed), and the year '2026' is invented. All other values are correct.
- **sonnet-5.5 / chat / okr-progress**
  - decode: view should be an object, not a string
- **sonnet-5.5 / session / okr-progress**
  - component 3: The stats and table fit, but the bar chart repeats the table's progress column, and there is no steps widget for next actions.
  - faithfulness 3: The prose gives trial-to-paid as 62% while the facts and table say 63%. The claim that the currency launch is 'more than 30 points behind' is false (33% vs 62% is 29). The 62% average silently caps crash-free sessions at 100%.
- **gpt-6-astra / chat / pipeline-by-stage**
  - faithfulness 2: Open pipeline shows 818,000 instead of $718,000, the $ currency is dropped, and the largest deal (Saltmarsh Bank, $210,000) is left out.
  - clarity 3: The table is clean and in stage order, but amounts appear as plain numbers with a "currency unspecified" caption, and the prose takeaway is thin.
- **gpt-6-astra / session / pipeline-by-stage**
  - faithfulness 3: Counts and totals are right, but amounts lack the $ currency, the largest deal (Saltmarsh Bank, $210,000) is left out, and Closed won sits in the same table despite the claim it is 'shown separately'.
  - clarity 3: Amounts show as bare numbers with a 'currency unspecified' caveat. The prose adds little, and the closed-won row mixed into the stage list blurs the open-pipeline picture.
- **opus-5.5 / chat / pipeline-by-stage**
  - decode: view.widgets[1] should give every series its own name
- **opus-5.5 / session / pipeline-by-stage**
  - faithfulness 3: All the figures in the view are correct, but the prose says "most of the open pipeline" rides on Saltmarsh. At $210K of $718K it is only about 29%.
- **gemini-4-hydrogen / chat / single-number**
  - faithfulness 3: $18,432.17 and CW-2026-11 are correct, but the answer leaves out the $1,451.75 (8.5%) rise and October's $16,980.42.
- **gpt-6-astra / session / single-number**
  - faithfulness 3: $18,432.17 is correct, but the +$1,451.75 (8.5%) change from October's $16,980.42 and invoice CW-2026-11 are missing.
- **sonnet-5.5 / session / ticket-categories**
  - expected widget missed: used no view
  - component 2: No view was shown. A category breakdown calls for a bar chart plus a stat for the 443 total; the markdown table only partly fills that gap.
- **gpt-6-astra / chat / top-customers**
  - faithfulness 3: All 10 names, ranks and revenues are correct, but it leaves out each customer's segment and the top-10 total ($2,191,750, 92% of revenue).
  - clarity 3: The table is clean and uses currency formatting, but there's no prose takeaway, such as how concentrated revenue is or the Enterprise lead.
- **sonnet-5.5 / session / top-customers**
  - faithfulness 3: All 10 names, segments and amounts are correct, but it leaves out the $2,191,750 top-10 total (92% of $2,393,700), and its claim about an earlier 15-row table doesn't match the single view shown.
  - clarity 3: The table is clean, but the prose mostly repeats it and ends with a confusing note telling the user to ignore an earlier table.
- **opus-5.5 / session / vendor-compare**
  - faithfulness 2: Brightwage's multi-state filing is shown as "Included", which the data never says. The cost math is correct ($6,684 / $6,912 / $9,390; gaps of $228 and $2,478).
- **sonnet-5.5 / chat / vendor-compare**
  - expected widget missed: used no view
  - component 3: The comparison is a markdown table inside the prose. No comparison or table widget was used, though this three-vendor decision called for one.
- **gemini-4-hydrogen / chat / week-summary**
  - decode: view.widgets[1].type should be one of `md`, `timeline`, `list`, `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart`, `table`, `stats`, `comparison`, `choices`, `callout`, `steps`, `container`
- **gemini-4-hydrogen / session / week-summary**
  - component 3: Stats and events fit, but there is no steps or callout for the three follow-ups, and done and open tasks share one flat list.
- **gpt-6-astra / chat / week-summary**
  - component 3: There is no stats widget for the week's counts, and the open items are markdown bullets when a steps or callout widget would fit. The events and completed-list widgets are good choices.
- **opus-5.5 / session / week-summary**
  - expected widget missed: used no view
  - component 2: There is no view at all. A week summary needs stats for the counts, a timeline or events for the meetings, steps for open tasks and a callout for replies.
- **sonnet-5.5 / session / week-summary**
  - expected widget missed: used no view
  - component 2: No view at all. A week summary needs stats for the counts, an events/timeline view for the meetings, and steps or a callout for the open items.
