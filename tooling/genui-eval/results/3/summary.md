# Generative UI eval, round 3

- commit: 7e5c1cc75e
- offer: generative-ui
- date: 2026-12-01
- models: gemini-4-hydrogen, gpt-6-astra, claude-opus-5-5, claude-sonnet-5-5
- judge: claude-opus-5-5
- cases: 16
- session prompt / tools (chars): 24403 / 55700
- widget types in the schema: md, timeline, list, channelMessage, events, cards, tags, agentUpdates, botCredential, chart, table, stats, comparison, choices, callout, steps, container

## Per model

| model | surface | runs | presented a view | valid first try | valid after retries | expected widget | session view read its data in the program | judge component / faithful / clarity | median prose words after view | median latency s | input tok (cached) / output tok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| gemini-4-hydrogen | chat | 16 | 15 | 14/15 | 15/15 | 100% | - | 4.6 / 4.4 / 4.1 | 32 | 21.7 | 203931 (124365) / 2885 |
| gemini-4-hydrogen | session | 16 | 14 | 14/14 | 14/14 | 100% | 14/14 | 4.6 / 4.6 / 3.9 | 36 | 19.3 | 44916 (22534) / 2961 |
| gpt-6-astra | chat | 16 | 15 | 15/15 | 15/15 | 100% | - | 4.4 / 4.3 / 4.0 | 25 | 20.7 | 116985 (112348) / 843 |
| gpt-6-astra | session | 16 | 15 | 15/15 | 15/15 | 100% | 15/15 | 4.3 / 3.9 / 3.6 | 24 | 29.9 | 73200 (69907) / 1408 |
| opus-5.5 | chat | 16 | 14 | 14/14 | 14/14 | 100% | - | 4.7 / 4.4 / 4.3 | 65 | 8.9 | 172488 (164370) / 972 |
| opus-5.5 | session | 16 | 14 | 14/14 | 14/14 | 100% | 14/14 | 4.8 / 4.4 / 4.4 | 51 | 9.2 | 65131 (60277) / 1015 |
| sonnet-5.5 | chat | 16 | 13 | 13/13 | 13/13 | 94% | - | 4.5 / 4.6 / 4.3 | 60 | 6.7 | 183793 (175706) / 928 |
| sonnet-5.5 | session | 16 | 14 | 14/14 | 14/14 | 100% | 8/14 | 4.7 / 4.6 / 4.3 | 80 | 6.7 | 64968 (58198) / 922 |

## Widget types used (final views)

- gemini-4-hydrogen / chat: stats 12, chart 8, table 4, list 2, timeline 1, callout 1, steps 1, choices 1, comparison 1, events 1
- gemini-4-hydrogen / session: stats 10, chart 7, table 4, list 2, timeline 1, callout 1, steps 1, choices 1, comparison 1, events 1
- gpt-6-astra / chat: chart 8, stats 7, md 5, list 2, table 2, timeline 1, callout 1, steps 1, choices 1, comparison 1, cards 1, events 1
- gpt-6-astra / session: stats 9, chart 7, md 5, table 3, list 2, timeline 1, steps 1, callout 1, choices 1, comparison 1, cards 1
- opus-5.5 / chat: stats 10, chart 9, table 3, timeline 2, steps 2, callout 2, choices 1, comparison 1, container 1, list 1
- opus-5.5 / session: stats 9, chart 9, table 3, timeline 1, callout 1, steps 1, choices 1, comparison 1, events 1, list 1
- sonnet-5.5 / chat: stats 8, chart 7, table 4, steps 2, callout 1, choices 1, comparison 1, timeline 1
- sonnet-5.5 / session: chart 9, stats 8, table 5, timeline 1, callout 1, steps 1, choices 1, comparison 1, events 1, list 1

## Per case (session): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | stats+chart+table 5/5/5 | stats+chart 4/4/3 | stats+chart+table 5/5/5 | stats+chart+table 5/5/5 |
| control-factual | no view 5/5/4 | no view 5/4/5 | no view 5/5/5 | no view 5/5/5 |
| email-volume | stats+chart 4/4/3 | stats+chart 4/5/3 | stats+chart 5/4/4 | stats+chart 5/2/4 |
| hiring-funnel | stats+chart 5/5/4 | chart 3/3/3 | stats+chart 5/4/4 | stats+chart+table 4/4/4 |
| incident-timeline | timeline 4/4/3 | stats+timeline 4/4/4 | timeline 4/4/3 | timeline 4/5/4 |
| launch-plan | callout+steps+list 4/4/3 | md+steps+list+callout 4/4/3 | callout+steps 5/5/4 | callout+steps 5/5/4 |
| meeting-time | choices 5/5/4 | choices 5/4/4 | choices 5/5/5 | choices 5/5/4 |
| mrr-trend | stats+chart 5/5/4 | stats+chart+md 4/4/4 | stats+chart 5/4/5 | stats+chart 5/5/4 |
| okr-progress | stats+table 4/5/4 | stats+chart+table+md 4/3/4 | stats+chart+table 4/4/4 | stats+chart+table 4/4/4 |
| pipeline-by-stage | stats+chart+table 5/5/4 | stats+table 4/3/3 | stats+chart+table 5/5/5 | stats+chart+table 5/5/5 |
| single-number | no view 5/4/4 | stats 5/4/3 | no view 5/4/5 | no view 5/5/5 |
| spend-by-month | stats+chart 5/5/5 | chart 5/4/4 | chart 5/4/4 | chart 5/5/4 |
| ticket-categories | stats+chart 5/5/5 | stats+chart 5/5/4 | stats+chart 5/4/4 | stats+chart 5/5/5 |
| top-customers | stats+table 4/4/4 | table 4/3/3 | stats+chart 5/4/5 | chart+table 5/4/4 |
| vendor-compare | comparison 5/5/4 | comparison+md 5/5/4 | comparison 5/5/5 | comparison 5/5/4 |
| week-summary | stats+events+list 3/4/3 | md+stats+list+cards 3/4/4 | stats+events+list 4/4/4 | stats+events+list 3/4/3 |

✗ = no expected widget type in the final view.

## Per case (chat): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | stats+chart+table 5/5/4 | chart+stats 4/4/4 | stats+chart+table 5/5/5 | stats+chart+table 5/3/4 |
| control-factual | no view 5/5/4 | no view 5/4/5 | no view 5/5/5 | no view 5/5/5 |
| email-volume | stats+chart 5/4/4 | stats+chart 5/4/4 | stats+chart 4/3/4 | stats+chart 4/4/4 |
| hiring-funnel | stats+chart 5/4/4 | chart 4/4/4 | stats+chart 5/4/4 | chart+stats 5/5/4 |
| incident-timeline | stats+timeline 4/3/4 | stats+timeline+md 4/5/5 | stats+timeline+steps 4/4/5 | ✗ no view 3/5/4 |
| launch-plan | callout+steps+list 4/4/4 | md+callout+steps+list 4/5/3 | callout+steps 5/5/4 | steps+callout 5/4/4 |
| meeting-time | choices 5/5/4 | md+choices 5/4/4 | choices 5/5/5 | choices 5/5/5 |
| mrr-trend | stats+chart 5/4/4 | chart+stats 5/4/5 | stats+chart+callout 5/4/4 | stats+chart 5/5/5 |
| okr-progress | stats+chart+table 4/5/4 | stats+table 4/5/4 | stats+chart+table 4/4/5 | chart+table+stats 4/5/4 |
| pipeline-by-stage | stats+chart+table 5/4/4 | chart+table 3/3/3 | stats+chart+table 5/5/4 | stats+table 4/5/4 |
| single-number | stats 5/4/4 | stats 5/4/4 | no view 5/5/4 | no view 5/5/4 |
| spend-by-month | stats+chart 5/5/5 | chart 5/4/4 | chart 5/3/4 | chart+stats 5/5/5 |
| ticket-categories | stats+chart 5/4/4 | stats+chart 5/5/4 | stats+chart 5/4/5 | chart 4/5/4 |
| top-customers | stats+table 4/5/5 | chart 4/4/4 | stats+chart 4/5/4 | table 4/4/4 |
| vendor-compare | comparison 5/5/5 | comparison+md 5/5/4 | comparison 5/5/3 | comparison 5/5/4 |
| week-summary | stats+events+list (retried) 3/4/3 | md+list+cards+events 3/4/3 | stats+timeline+container+list 4/5/4 | stats+timeline+steps 4/4/4 |

✗ = no expected widget type in the final view.

## Failures and low scores

- **gpt-6-astra / session / budget-vs-actual**
  - clarity 3: Readers have to work out each department's over/under from the bars, large numbers lack $ formatting, and the subtitle's note about currency and year adds clutter.
- **sonnet-5.5 / chat / budget-vs-actual**
  - faithfulness 3: The prose wrongly calls Engineering the biggest overrun in dollars at +$68,400, but Marketing's +$78,700 is larger. The caption also says rows are sorted by variance % when the negative rows are out of order.
- **gemini-4-hydrogen / session / email-volume**
  - clarity 3: The prose is vague ("multi-day lulls") and never names the weekend pattern. The 21 full ISO date labels clutter the axis, and calling the average a "goal" could mislead.
- **gpt-6-astra / session / email-volume**
  - clarity 3: The prose is vague: it never names the busiest day (Nov 25, 102) or the low weekends, and repeats the subtitle's received-only note. The full ISO date labels clutter the axis.
- **opus-5.5 / chat / email-volume**
  - faithfulness 3: The view's numbers all match the data (1053, 211, 50.1, 102 on Nov 25). But the prose says volume rose each week, and week 3 (348) was lower than week 2 (377).
- **sonnet-5.5 / session / email-volume**
  - faithfulness 2: The prose gives the range as Nov 11 to Dec 1 instead of Nov 10 to 30, and says weekdays run 55 to 100 when the data includes 38, 49, 54 and 102.
- **gpt-6-astra / session / hiring-funnel**
  - component 3: The horizontal bar chart suits a funnel, but there are no stats for the 1.4% overall conversion or the biggest drop-off.
  - faithfulness 3: All six stage counts are correct and in order, but the answer leaves out the 3 of 214 (1.4%) conversion, the 128-candidate (60%) drop and the 71% drop from Onsite to Offer.
  - clarity 3: The chart is easy to read, but the prose and subtitle only add a disclaimer and give no takeaway about where candidates are lost.
- **gemini-4-hydrogen / chat / incident-timeline**
  - faithfulness 3: Duration is shown as 41 min (from the 14:00 cert expiry), but the facts give about 39 minutes of impact. Other times, names and counts are correct.
- **gemini-4-hydrogen / session / incident-timeline**
  - clarity 3: Event titles are raw chat messages ("I am IC", "Found it") instead of short summaries, and authors sit in the description slot. The prose does give a useful takeaway.
- **opus-5.5 / session / incident-timeline**
  - clarity 3: Event titles are raw chat and bot messages ("Found it:", "I am IC"), with authors placed in the description, so the timeline is noisy instead of summarized.
- **sonnet-5.5 / chat / incident-timeline**
  - expected widget missed: used no view
  - component 3: The answer uses a markdown bullet list where a timeline widget would fit this sequence of events better, and it has no callout for the cause or the follow-up.
- **gemini-4-hydrogen / session / launch-plan**
  - clarity 3: Dates mix formats ("Nov 21" vs "2026-12-12"), the blocker shows up three times across widgets, and the prose mostly restates the counts.
- **gpt-6-astra / chat / launch-plan**
  - clarity 3: It's hard to scan: four sections, long caveat-heavy descriptions, and owner fields like 'Release owner, Tom, Marcus, Dana and Lena'.
- **gpt-6-astra / session / launch-plan**
  - clarity 3: Heavy caveat text and disclaimers clutter the view, and the document mention has an empty name; the closing prose gives a useful takeaway.
- **gpt-6-astra / session / okr-progress**
  - faithfulness 3: The chart caps crash-free sessions at 100% instead of the true 110%, and "Q4 2026" is a year that appears nowhere in the data. Other values match.
- **gpt-6-astra / chat / pipeline-by-stage**
  - component 3: The bar chart plots deal count instead of stage value, there are no stat tiles for open pipeline or largest deal, and the deal-level table is long.
  - faithfulness 3: Deal rows and counts are correct, but stage totals and the $718,000 open pipeline are missing, and amounts use a generic 'XXX' marker instead of $.
  - clarity 3: Readers have to add up 12 rows to get each stage's value, and the 'XXX' currency label is confusing. The prose gives a useful but brief takeaway.
- **gpt-6-astra / session / pipeline-by-stage**
  - faithfulness 3: Stage counts and totals are correct, but the $ is dropped and labelled 'currency not specified', and the largest deal (Saltmarsh Bank, $210,000) is never mentioned.
  - clarity 3: The layout is clean, but the currency disclaimer is repeated three times, and the prose only briefly notes that Proposal holds the most value.
- **gpt-6-astra / session / single-number**
  - clarity 3: The prose only repeats the caption's payment note and skips the month-over-month change that would have given the takeaway.
- **opus-5.5 / chat / spend-by-month**
  - faithfulness 3: All six values, the order and the $11,618.28 total are correct, but the dollar unit is dropped and the answer claims the currency is unknown.
- **gpt-6-astra / session / top-customers**
  - faithfulness 3: All ten names, ranks and amounts are correct, but it leaves out the segment column and the top-10 total of $2,191,750 (92% of $2,393,700).
  - clarity 3: The table is clean and formatted as currency, but the prose only repeats the caption's method note and gives no takeaway such as concentration or the Enterprise lead.
- **opus-5.5 / chat / vendor-compare**
  - clarity 3: The widget is clear and puts the recommended vendor first, but the prose shows raw LaTeX ("$$6{,}912 - 6{,}684 = 228$$ dollars") that a reader can't easily parse.
- **gemini-4-hydrogen / chat / week-summary**
  - decode: view.widgets[1].type should be one of `md`, `timeline`, `list`, `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart`, `table`, `stats`, `comparison`, `choices`, `callout`, `steps`, `container`
  - component 3: The stats and events widgets fit, but the open tasks and the 3 replies sit in plain lists. There is no steps widget or callout to point to what needs action.
  - clarity 3: Done and open tasks are mixed together, and the emails needing a reply aren't separated from the others. The prose gives a useful takeaway but has no due dates.
- **gemini-4-hydrogen / session / week-summary**
  - component 3: The stats and events widgets fit, but there is no callout or steps widget for the three replies and open tasks, and tasks are listed as "document" entities.
  - clarity 3: Done and open tasks are mixed in one list with no due dates or urgency order, and the prose is vague instead of naming Orion due 12-02 first.
- **gpt-6-astra / chat / week-summary**
  - component 3: Events, lists and email cards fit, but there's no stats row for the 6/5/3/3 counts and no callout or steps for the three urgent replies.
  - clarity 3: No headline numbers or due dates in the prose, the opening line is vague ("returned activity"), and the prose mostly repeats the list titles.
- **gpt-6-astra / session / week-summary**
  - component 3: Stats, lists and email cards fit, but the 6 meetings get no events/timeline widget, and open tasks sit in a plain list rather than steps or a callout.
- **sonnet-5.5 / session / week-summary**
  - component 3: Stats and events fit, but there are no steps or callout for the open items. The task list mixes done and open tasks, and the tasks are typed as "document".
  - clarity 3: The prose gives a good takeaway, but open items are listed in the order Dec 3, Dec 2, Dec 4 instead of by due date. The single task list doesn't separate done from open.
