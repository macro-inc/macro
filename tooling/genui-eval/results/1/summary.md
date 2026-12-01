# Generative UI eval, round 1

- commit: ab613ec91c
- offer: generative-ui
- date: 2026-12-01
- models: gemini-4-hydrogen, gpt-6-astra, claude-opus-5-5, claude-sonnet-5-5
- judge: claude-opus-5-5
- cases: 16
- session prompt / tools (chars): 23808 / 53324
- widget types in the schema: md, timeline, list, channelMessage, events, cards, tags, agentUpdates, botCredential, chart, table, stats, comparison, choices, callout, steps, container

## Per model

| model | surface | runs | presented a view | valid first try | valid after retries | expected widget | session view read its data in the program | judge component / faithful / clarity | median prose words after view | median latency s | input tok (cached) / output tok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| gemini-4-hydrogen | chat | 16 | 14 | 11/14 | 13/14 | 81% | - | 4.5 / 4.5 / 4.1 | 22 | 22.7 | 211884 (128348) / 2702 |
| gemini-4-hydrogen | session | 16 | 13 | 10/13 | 13/13 | 94% | 11/13 | 4.4 / 4.6 / 4.2 | 32 | 21.1 | 45591 (23656) / 2634 |
| gpt-6-astra | chat | 16 | 14 | 14/14 | 14/14 | 94% | - | 4.3 / 4.0 / 3.8 | 0 | 18.2 | 122168 (117478) / 903 |
| gpt-6-astra | session | 16 | 13 | 13/13 | 13/13 | 88% | 1/13 | 4.2 / 4.0 / 3.7 | 21 | 29.2 | 50124 (47211) / 1335 |
| opus-5.5 | chat | 16 | 11 | 11/11 | 11/11 | 81% | - | 4.2 / 4.5 / 3.9 | 110 | 10.5 | 153678 (145967) / 1007 |
| opus-5.5 | session | 16 | 12 | 11/12 | 12/12 | 88% | 3/12 | 4.4 / 4.4 / 4.1 | 75 | 11.5 | 61219 (56495) / 1214 |
| sonnet-5.5 | chat | 16 | 9 | 9/9 | 9/9 | 69% | - | 3.9 / 4.5 / 4.3 | 79 | 6.3 | 153374 (145967) / 902 |
| sonnet-5.5 | session | 16 | 11 | 0/11 | 11/11 | 81% | 4/11 | 3.9 / 4.6 / 4.1 | 95 | 11.1 | 85096 (76672) / 1447 |

## Widget types used (final views)

- gemini-4-hydrogen / chat: stats 9, chart 8, table 4, callout 3, timeline 2, md 1, cards 1, comparison 1
- gemini-4-hydrogen / session: stats 11, chart 9, table 5, callout 3, timeline 1, steps 1, cards 1, comparison 1, events 1, list 1
- gpt-6-astra / chat: chart 7, md 6, stats 5, callout 5, table 3, timeline 2, steps 1, comparison 1, list 1, events 1
- gpt-6-astra / session: stats 9, chart 6, callout 5, md 5, table 3, timeline 1, steps 1, comparison 1, list 1, events 1
- opus-5.5 / chat: chart 8, stats 6, table 5, callout 3, comparison 1, timeline 1, steps 1, md 1
- opus-5.5 / session: chart 9, stats 8, table 5, timeline 1, callout 1, steps 1, comparison 1
- sonnet-5.5 / chat: chart 7, table 6, stats 5, callout 2
- sonnet-5.5 / session: chart 8, stats 6, table 6, callout 2, events 1, steps 1

## Per case (session): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | stats+chart+table (retried) 5/5/4 | chart+stats 4/4/4 | stats+chart+table 5/3/4 | stats+chart+table (retried) 5/5/5 |
| control-factual | no view 5/5/4 | no view 5/4/5 | no view 5/5/5 | no view 5/5/4 |
| email-volume | stats+chart (retried) 4/4/4 | stats+chart 4/4/3 | stats+chart 4/4/4 | stats+chart (retried) 4/4/4 |
| hiring-funnel | stats+chart+table 4/5/4 | chart 3/4/3 | chart+table 4/3/4 | chart+table (retried) 4/5/4 |
| incident-timeline | stats+timeline 4/3/4 | callout+stats+timeline+steps+md 5/4/4 | stats+timeline 4/5/4 | ✗ no view 2/4/4 |
| launch-plan | callout+steps+cards 5/5/4 | ✗ no view | callout+steps 5/5/4 | ✗ no view 2/5/4 |
| meeting-time | ✗ no view 2/5/4 | ✗ no view 1/2/3 | ✗ no view 2/5/4 | ✗ no view 2/3/3 |
| mrr-trend | stats+chart 5/4/5 | stats+chart+callout 5/5/4 | stats+chart 5/3/4 | stats+chart (retried) 5/5/5 |
| okr-progress | stats+chart+table+callout 3/4/4 | stats+table+callout+md 4/4/4 | stats+chart+table 4/4/4 | stats+chart+table (retried) 3/5/4 |
| pipeline-by-stage | stats+chart+table 5/5/4 | stats+table 4/4/4 | stats+chart+table 5/5/5 | chart+table (retried) 4/5/4 |
| single-number | no view 5/5/4 | stats 5/3/3 | no view 5/5/4 | no view 5/4/5 |
| spend-by-month | stats+chart 5/5/5 | chart 5/4/3 | chart 5/5/3 | chart (retried) 4/5/4 |
| ticket-categories | stats+chart 5/5/5 | stats+chart+md 5/5/4 | stats+chart 5/5/5 | chart (retried) 4/5/3 |
| top-customers | stats+chart+table 5/4/4 | table 4/3/3 | stats+chart+table 5/5/4 | stats+table (retried) 4/5/4 |
| vendor-compare | comparison (retried) 5/5/4 | comparison+md+callout 5/5/4 | comparison (retried) 5/5/4 | table+callout (retried) 4/5/4 |
| week-summary | stats+callout+events+list 4/4/4 | md+callout+stats+list+events 4/5/4 | ✗ no view 3/4/4 | stats+events+steps+callout (retried) 5/4/4 |

✗ = no expected widget type in the final view.

## Per case (chat): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | stats+chart+table 5/5/5 | md+stats+chart 4/3/3 | stats+chart+table+callout 5/4/3 | stats+chart+table 5/5/4 |
| control-factual | no view 5/5/4 | no view 5/4/5 | no view 5/5/5 | no view 5/5/5 |
| email-volume | stats+chart 5/4/4 | stats+chart 5/4/4 | stats+chart 5/5/4 | stats+chart+table 4/4/4 |
| hiring-funnel | stats+chart 5/3/4 | chart 3/4/3 | chart+table 4/3/4 | chart+table 4/3/4 |
| incident-timeline | stats+callout+timeline 5/3/4 | md+timeline+callout 5/4/4 | ✗ no view 2/4/4 | ✗ no view 3/5/4 |
| launch-plan | ✗ md+timeline+cards (retried) 3/4/3 | md+callout+timeline+steps 4/4/3 | ✗ no view 3/5/4 | ✗ no view 2/5/4 |
| meeting-time | ✗ no view 2/5/4 | ✗ no view 2/4/3 | ✗ no view 2/5/4 | ✗ no view 2/4/4 |
| mrr-trend | stats+chart+callout 5/5/4 | callout+stats+chart 5/4/4 | stats+chart 5/4/4 | stats+chart+callout 5/3/4 |
| okr-progress | stats+chart+table+callout (retried) 4/5/4 | callout+table+md 4/5/4 | stats+chart+table+callout 4/5/4 | stats+table+callout 4/5/4 |
| pipeline-by-stage | stats+chart+table 5/5/4 | stats+chart+table 5/4/4 | stats+chart+table 4/5/3 | stats+chart+table 5/4/4 |
| single-number | stats 5/4/4 | stats 5/4/4 | no view 5/5/4 | no view 5/4/5 |
| spend-by-month | chart 5/5/4 | chart 5/4/4 | chart 5/5/5 | chart 5/5/5 |
| ticket-categories | stats+chart 5/5/5 | chart 4/4/5 | chart 4/4/4 | chart 4/5/4 |
| top-customers | table 4/4/3 | table 4/3/3 | table 4/5/4 | table 4/5/5 |
| vendor-compare | comparison 5/5/5 | comparison+md+callout 5/5/4 | comparison 5/5/4 | ✗ no view 3/5/4 |
| week-summary | ✗ invalid | md+list+events 3/4/3 | stats+timeline+steps+callout+md 5/3/3 | ✗ no view 2/5/4 |

✗ = no expected widget type in the final view.

## Failures and low scores

- **gemini-4-hydrogen / session / budget-vs-actual**
  - decode: view is missing "widgets"
- **gpt-6-astra / chat / budget-vs-actual**
  - faithfulness 3: All figures and the $101,250 total overrun are correct, but they use number format instead of currency, and Marketing's +18.7% is never shown.
  - clarity 3: The amounts have no $, and readers have to work out each department's over/under from the bars themselves.
- **opus-5.5 / chat / budget-vs-actual**
  - clarity 3: The prose contradicts the warning box instead of fixing it, which confuses the takeaway; the table sorting and labels are otherwise clear.
- **opus-5.5 / session / budget-vs-actual**
  - faithfulness 3: The view's numbers are all correct, but the prose wrongly calls Engineering ($68K) the biggest dollar overspend when Marketing is higher at $78.7K.
- **sonnet-5.5 / session / budget-vs-actual**
  - decode: view is missing "widgets"
- **gemini-4-hydrogen / session / email-volume**
  - decode: view is missing "widgets"
- **gpt-6-astra / session / email-volume**
  - clarity 3: The prose only repeats the view and skips the main takeaway that weekends are low, and the full ISO dates make the x-axis cluttered.
- **sonnet-5.5 / session / email-volume**
  - decode: view is missing "widgets"
- **gemini-4-hydrogen / chat / hiring-funnel**
  - faithfulness 3: All counts and rates are right, but the prose's "strong conversion from onsite" is wrong: only 5 of 17 onsite candidates (29%) got offers.
- **gpt-6-astra / chat / hiring-funnel**
  - component 3: The horizontal bar chart suits a funnel, but there are no stats for the 1.4% overall conversion or the biggest drop.
  - clarity 3: The chart is cleanly labeled, but there is no prose or stat giving the takeaway, so the reader has to work out conversion and drop-off.
- **gpt-6-astra / session / hiring-funnel**
  - component 3: The horizontal bar chart in stage order suits a funnel, but there's no stats widget for the 1.4% overall conversion or the biggest drop.
  - clarity 3: The chart is cleanly labeled, but the prose only repeats what the view shows and gives no takeaway about where candidates drop off.
- **opus-5.5 / chat / hiring-funnel**
  - faithfulness 3: Stage counts and conversions are correct, but the prose names Onsite→Offer as the biggest drop, contradicting the fact that it is Applied→Recruiter screen (a 60% drop).
- **opus-5.5 / session / hiring-funnel**
  - faithfulness 3: All counts and percentages are correct, but the prose names onsite→offer as the biggest drop, contradicting the stated fact of applied→recruiter screen (60%).
- **sonnet-5.5 / chat / hiring-funnel**
  - faithfulness 3: All counts and percentages are correct, but the prose names Onsite to Offer as the weakest step and leaves out the stated biggest drop: Applied to Recruiter screen, 60%.
- **sonnet-5.5 / session / hiring-funnel**
  - decode: view is missing "widgets"
- **gemini-4-hydrogen / chat / incident-timeline**
  - faithfulness 3: The outage window is given as 41 min (14:00–14:41), but the facts say about 39 minutes of impact (14:02–14:41). All other times, names and figures match.
- **gemini-4-hydrogen / session / incident-timeline**
  - faithfulness 3: It says 41 min of outage (2:00–2:41) instead of the ~39 minutes of impact from the 2:02 alert. Other times, names and the ~1,140 count are correct.
- **opus-5.5 / chat / incident-timeline**
  - expected widget missed: used no view
  - component 2: The answer uses no view. A sequence of timestamped events belongs in a timeline widget, and the follow-up fits a callout. A markdown list stands in for both.
- **sonnet-5.5 / chat / incident-timeline**
  - expected widget missed: used no view
  - component 3: The answer has no view. A timeline widget would suit this sequence of events and a callout would suit the impact and follow-up, but they're written as markdown bullets instead.
- **sonnet-5.5 / session / incident-timeline**
  - expected widget missed: used no view
  - component 2: There's no view: the incident sequence calls for a timeline widget and the follow-up for a callout. A markdown list only partly makes up for this.
- **gemini-4-hydrogen / chat / launch-plan**
  - decode: view.widgets[1].type should be one of `md`, `timeline`, `list`, `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart`, `container`
  - expected widget missed: used md, timeline, cards
  - component 3: There is no steps widget. A long markdown block, a timeline and cards all present the same tasks, and the timeline mixes dated and undated entries.
  - clarity 3: The same tasks appear three times (status list, ownership summary, timeline). The prose only restates the view and doesn't flag the blocked SDK risk.
- **gpt-6-astra / chat / launch-plan**
  - clarity 3: The answer is long and full of caveats, and "who does what" is split across markdown and steps. It takes effort to see the status of each owner at a glance.
- **gpt-6-astra / session / launch-plan**
  - run error: still calling tools after three tool rounds
  - expected widget missed: used no view
- **opus-5.5 / chat / launch-plan**
  - expected widget missed: used no view
  - component 3: No view; a steps widget fits a launch plan, and the markdown tables only partly stand in for it.
- **sonnet-5.5 / chat / launch-plan**
  - expected widget missed: used no view
  - component 2: This is a launch plan with owners and statuses, so it called for a steps view. The answer gave only markdown prose and a table.
- **sonnet-5.5 / session / launch-plan**
  - expected widget missed: used no view
  - component 2: A launch plan with owners and statuses calls for a steps view, but the answer is markdown prose only.
- **gemini-4-hydrogen / chat / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one of three slots, which is what a choices widget is for. Instead the slots appear only as a prose bulleted list.
- **gemini-4-hydrogen / session / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one of three slots, so a choices widget was the right fit. The answer gives a prose bullet list and no view.
- **gpt-6-astra / chat / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one of three slots, which calls for a choices widget. The answer gives only a prose list, so there is nothing to select.
  - clarity 3: The list is easy to read, but it doesn't ask the user to pick a slot. It leaves out weekday names, and favouring Monday as "earliest" adds little.
- **gpt-6-astra / session / meeting-time**
  - expected widget missed: used no view
  - component 1: The user has to pick a slot, so a choices widget was needed, but none was shown and only one slot appears in prose.
  - faithfulness 2: The Monday slot is correct, but the Tue 14:30 and Thu 11:00 options and the note about Marcus being away Wednesday are all left out.
  - clarity 3: The text is short and says nothing is booked, but it doesn't ask the user to confirm or pick, and it hides that other slots exist.
- **opus-5.5 / chat / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one slot, which suits a choices widget, but there's no view at all, only a markdown table in the prose.
- **opus-5.5 / session / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one of three slots, which calls for a choices widget. The answer uses only a prose list, so there's nothing to click.
- **sonnet-5.5 / chat / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one of three slots, which calls for a choices widget. The answer shows a plain numbered list in prose instead.
- **sonnet-5.5 / session / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one of three slots, which calls for a choices widget. The answer used only a numbered prose list.
  - faithfulness 3: The three slots, the Eastern time zone and the note about Marcus on Wednesday are correct. But it says Tuesday gives the most notice, when Thursday is the latest slot.
  - clarity 3: The opening says it will check the inputs before giving times, then gives the times anyway. The hedging clutters the answer, but the slot list itself is easy to read.
- **opus-5.5 / session / mrr-trend**
  - faithfulness 3: The view's numbers are correct, but the prose claims gains rose from $8–9k "since spring", when March was $13.7k and May $12.5k. It also skips the ~$10,436 full-year average.
- **sonnet-5.5 / chat / mrr-trend**
  - faithfulness 3: The month-over-month delta says 1.0%, but Oct to Nov growth is $13.4k on $503.4k, about 2.7%. The other figures check out: the $33.2k gap, 94% of goal, $13.5k and $10.4k averages, and the $530.3k projection.
- **sonnet-5.5 / session / mrr-trend**
  - decode: view is missing "widgets"
- **gemini-4-hydrogen / chat / okr-progress**
  - decode: view.widgets[3] is missing "type"
- **gemini-4-hydrogen / session / okr-progress**
  - component 3: Stats and table fit well, but there are no steps or next actions for the lagging KRs, and the bar chart repeats the table's Progress column.
- **sonnet-5.5 / session / okr-progress**
  - decode: view is missing "widgets"
  - component 3: The stat and table fit, but the bar chart repeats the table's progress column, and there are no steps for next actions on the lagging KRs.
- **opus-5.5 / chat / pipeline-by-stage**
  - clarity 3: The stage-order chart and grouped table read well, but the prose repeats the stage breakdown and the open/won/total split already shown in the view, which adds clutter.
- **sonnet-5.5 / session / pipeline-by-stage**
  - decode: view is missing "widgets"
- **gpt-6-astra / session / single-number**
  - faithfulness 3: $18,432.17 and CW-2026-11 are correct, but it leaves out the expected +$1,451.75 (8.5%) change from October's $16,980.42.
  - clarity 3: The stat has a clear title and currency format, but the prose only repeats the view and gives no takeaway, such as the month-over-month increase.
- **gpt-6-astra / session / spend-by-month**
  - clarity 3: Axis labels are raw ISO dates ("2026-06-01") instead of month names. The prose only repeats the currency caveat and never mentions the total, the October peak or the September dip.
- **opus-5.5 / session / spend-by-month**
  - clarity 3: The chart is clean and the takeaways are useful, but the prose wraps amounts in LaTeX ($$\$11{,}618.28$$), which may show as raw markup or as broken display math.
- **sonnet-5.5 / session / spend-by-month**
  - decode: view is missing "widgets"
- **sonnet-5.5 / session / ticket-categories**
  - decode: view is missing "widgets"
  - clarity 3: The chart is clear and sorted, but the prose repeats every count from the chart in a bullet list. Only the 72% concentration point and the offer to pull ticket samples add anything new.
- **gemini-4-hydrogen / chat / top-customers**
  - clarity 3: The table is well formatted, but the prose only repeats the title and gives no takeaway, such as the 92% concentration or Enterprise leading.
- **gpt-6-astra / chat / top-customers**
  - faithfulness 3: All 10 names, values, segments and ranks are correct, but it drops the $2,191,750 total and the 92% share, and it shows revenue as plain numbers with no $.
  - clarity 3: The table is clean and ranked, but it has no currency formatting and no prose, so the key takeaway (the top 10 make up 92% of revenue) is missing. The caption's note about an unknown currency adds doubt.
- **gpt-6-astra / session / top-customers**
  - faithfulness 3: All 10 names, amounts and ranks are correct, but the answer drops segment, leaves out the $ currency the facts give (it says no currency was provided), and omits the $2,191,750 total (92% share).
  - clarity 3: The table is easy to scan, but the amounts have no currency, and the prose only adds caveats, not the takeaway that the top 10 make up 92% of revenue.
- **sonnet-5.5 / session / top-customers**
  - decode: view is missing "widgets"
- **gemini-4-hydrogen / session / vendor-compare**
  - decode: view is missing "widgets"
- **opus-5.5 / session / vendor-compare**
  - decode: view is missing "widgets"
- **sonnet-5.5 / chat / vendor-compare**
  - expected widget missed: used no view
  - component 3: No view was shown. A prose markdown table covers the data, but this vendor decision called for a comparison widget or a structured table.
- **sonnet-5.5 / session / vendor-compare**
  - decode: view is missing "widgets"
- **gemini-4-hydrogen / chat / week-summary**
  - run error: still calling tools after three tool rounds
  - decode: view.widgets[1].type should be one of `md`, `timeline`, `list`, `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart`, `container`
  - expected widget missed: used no view
- **gpt-6-astra / chat / week-summary**
  - component 3: The events list and the open-task list fit the data. Missing: a stats row for the counts (6 meetings, 5 threads, 3 done, 3 open) and a callout for the three replies. Tasks are also typed as documents.
  - clarity 3: Open tasks are sorted by due date and easy to scan. But there are no headline numbers, the urgent replies are buried in a trailing sentence, and the meetings come last.
- **opus-5.5 / chat / week-summary**
  - faithfulness 3: The three done tasks show their completion dates in the 'due' field. Prose says Orion wants an answer by Dec 2, but that's the user's task due date. Hiring panel attendee count dropped.
  - clarity 3: Prose mostly repeats the view and has to explain the mislabeled dates. Attendee counts show on some meetings but not others.
- **opus-5.5 / session / week-summary**
  - expected widget missed: used no view
  - component 3: There is no view. A weekly summary needs stats for the counts, a timeline or event list for the meetings, and steps or a callout for the replies due. The prose lists with mentions only partly make up for that.
- **sonnet-5.5 / chat / week-summary**
  - expected widget missed: used no view
  - component 2: No view at all; a multi-part weekly summary needed stats for the counts, a timeline for meetings, steps for open tasks and a callout for replies.
- **sonnet-5.5 / session / week-summary**
  - decode: view is missing "widgets"
