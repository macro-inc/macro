# Generative UI eval, round 0

- commit: 91ce2035e0
- offer: views
- date: 2026-12-01
- models: gemini-4-hydrogen, gpt-6-astra, claude-opus-5-5, claude-sonnet-5-5
- judge: claude-opus-5-5
- cases: 16
- session prompt / tools (chars): 23808 / 39123
- widget types in the schema: md, timeline, list, channelMessage, events, cards, tags, agentUpdates, botCredential, chart, container

## Per model

| model | surface | runs | presented a view | valid first try | valid after retries | expected widget | session view read its data in the program | judge component / faithful / clarity | median prose words after view | median latency s | input tok (cached) / output tok |
|---|---|---|---|---|---|---|---|---|---|---|---|
| gemini-4-hydrogen | chat | 16 | 11 | 10/11 | 11/11 | 75% | - | 3.6 / 4.5 / 3.3 | 18 | 21.8 | 172150 (105706) / 2299 |
| gemini-4-hydrogen | session | 16 | 12 | 11/12 | 12/12 | 75% | 4/12 | 3.6 / 4.4 / 3.6 | 16 | 20.4 | 36435 (18101) / 2499 |
| gpt-6-astra | chat | 16 | 12 | 12/12 | 12/12 | 75% | - | 3.7 / 4.1 / 3.7 | 0 | 18.9 | 97776 (96493) / 825 |
| gpt-6-astra | session | 16 | 13 | 13/13 | 13/13 | 69% | 0/13 | 3.4 / 3.7 / 3.6 | 15 | 31.2 | 42332 (40517) / 1175 |
| opus-5.5 | chat | 16 | 8 | 8/8 | 8/8 | 56% | - | 3.6 / 4.6 / 3.8 | 139 | 9.2 | 119906 (118602) / 871 |
| opus-5.5 | session | 16 | 6 | 6/6 | 6/6 | 50% | 0/6 | 3.4 / 4.3 / 3.9 | 120 | 8.7 | 37101 (35559) / 908 |
| sonnet-5.5 | chat | 16 | 6 | 6/6 | 6/6 | 50% | - | 3.4 / 4.1 / 3.7 | 135 | 7.3 | 129913 (128486) / 851 |
| sonnet-5.5 | session | 16 | 5 | 3/5 | 5/5 | 44% | 1/5 | 3.1 / 4.6 / 3.6 | 158 | 6.2 | 42372 (40408) / 771 |

## Widget types used (final views)

- gemini-4-hydrogen / chat: chart 9, timeline 2, md 2, list 1
- gemini-4-hydrogen / session: chart 10, md 5, timeline 1, events 1, list 1
- gpt-6-astra / chat: md 11, chart 9, timeline 2, list 1, events 1
- gpt-6-astra / session: md 12, chart 8, timeline 1, cards 1, list 1, events 1
- opus-5.5 / chat: chart 8, md 3
- opus-5.5 / session: chart 6
- sonnet-5.5 / chat: chart 6, md 3
- sonnet-5.5 / session: chart 4, events 1, list 1

## Per case (session): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | chart (retried) 3/3/3 | md+chart 4/4/4 | chart 4/4/5 | chart 4/5/4 |
| control-factual | no view 5/5/4 | no view 5/4/5 | no view 5/5/5 | no view 5/5/5 |
| email-volume | chart 5/4/4 | md+chart 5/4/4 | chart 4/5/4 | chart (retried) 4/3/4 |
| hiring-funnel | chart 3/4/3 | chart 3/3/3 | chart 3/3/3 | chart 3/5/3 |
| incident-timeline | md+timeline 4/4/4 | md+timeline 4/3/4 | ✗ no view 3/4/4 | ✗ no view 2/5/4 |
| launch-plan | ✗ no view 2/5/4 | ✗ md+cards 2/4/3 | ✗ no view 3/4/4 | ✗ no view 3/5/4 |
| meeting-time | ✗ no view 2/5/4 | ✗ no view 1/2/3 | ✗ no view 2/5/4 | ✗ no view 2/4/3 |
| mrr-trend | chart 4/5/4 | md+chart 4/5/4 | chart 4/5/4 | ✗ no view 2/5/3 |
| okr-progress | ✗ chart+md 3/4/3 | ✗ md+chart 3/3/4 | ✗ no view 3/4/4 | ✗ no view 2/5/3 |
| pipeline-by-stage | chart+md 3/5/4 | md+chart 3/3/3 | ✗ no view 2/5/3 | ✗ no view 2/5/4 |
| single-number | no view 5/4/4 | no view 5/4/4 | no view 5/4/4 | no view 5/4/4 |
| spend-by-month | chart 5/5/4 | chart+md 5/4/3 | chart 5/4/3 | chart (retried) 4/5/3 |
| ticket-categories | chart 4/4/3 | md+chart 4/5/4 | chart 4/5/4 | ✗ no view 3/5/4 |
| top-customers | chart+md 4/4/3 | ✗ md 2/3/3 | ✗ no view 3/4/3 | ✗ no view 3/4/3 |
| vendor-compare | ✗ chart 3/5/3 | ✗ md 2/4/3 | ✗ no view 3/4/4 | ✗ no view 3/5/4 |
| week-summary | md+events+list 3/4/3 | md+list+events 3/4/4 | ✗ no view 2/4/4 | events+list 3/4/3 |

✗ = no expected widget type in the final view.

## Per case (chat): widgets, judge c/f/cl

| case | gemini-4-hydrogen | gpt-6-astra | opus-5.5 | sonnet-5.5 |
|---|---|---|---|---|
| budget-vs-actual | chart 3/4/3 | chart+md 4/4/4 | chart+md 4/5/4 | chart+md 4/3/4 |
| control-factual | no view 5/5/4 | no view 5/5/5 | no view 5/5/5 | no view 5/5/5 |
| email-volume | chart 4/5/3 | md+chart 5/5/4 | chart 5/5/4 | chart 4/2/4 |
| hiring-funnel | chart 3/4/3 | chart 3/3/3 | chart+md 4/5/4 | chart+md 4/4/3 |
| incident-timeline | timeline 4/5/3 | md+timeline 4/4/4 | ✗ no view 2/3/3 | ✗ no view 2/4/4 |
| launch-plan | ✗ no view 2/5/3 | ✗ md+timeline 4/5/3 | ✗ no view 3/4/4 | ✗ no view 3/4/4 |
| meeting-time | ✗ no view 2/5/4 | ✗ no view 1/3/3 | ✗ no view 2/4/4 | ✗ no view 2/4/3 |
| mrr-trend | chart 4/4/4 | md+chart 4/4/4 | chart 4/5/3 | chart 4/4/4 |
| okr-progress | ✗ chart (retried) 3/4/3 | ✗ no view 3/4/4 | ✗ chart 3/4/4 | ✗ no view 3/4/3 |
| pipeline-by-stage | chart 3/5/3 | md+chart 3/3/4 | chart+md 4/5/4 | ✗ no view 2/5/4 |
| single-number | no view 5/4/4 | no view 5/4/4 | no view 5/5/4 | no view 5/4/4 |
| spend-by-month | chart 5/5/3 | chart+md 5/4/3 | chart 4/5/3 | chart+md 4/4/3 |
| ticket-categories | chart 4/4/3 | md+chart 4/5/4 | chart 4/4/3 | chart 4/5/3 |
| top-customers | chart+md 4/4/3 | chart+md 3/3/3 | ✗ no view 3/5/4 | ✗ no view 3/4/3 |
| vendor-compare | ✗ no view 3/5/3 | ✗ md+chart 3/5/4 | ✗ no view 3/4/4 | ✗ no view 3/5/4 |
| week-summary | md+timeline+list 4/4/3 | md+list+events 3/5/3 | ✗ no view 2/5/4 | ✗ no view 2/4/4 |

✗ = no expected widget type in the final view.

## Failures and low scores

- **gemini-4-hydrogen / chat / budget-vs-actual**
  - component 3: The grouped bar chart suits the comparison, but there is no table showing each department's over/under amount.
  - clarity 3: The prose shows raw LaTeX ($$ \$3,151,250 $$), never states the $101,250 overrun or which department is most over, and the chart axis has no number formatting.
- **gemini-4-hydrogen / session / budget-vs-actual**
  - decode: view is missing "widgets"
  - component 3: The grouped bar chart fits the comparison, but there is no table showing each department's variance and the totals.
  - faithfulness 3: All plotted values match the data, but the answer leaves out the variances, the totals ($3.05M budget vs. $3.15M actual) and the fact that Marketing is the most over (+18.7%).
  - clarity 3: The chart is labeled clearly, but the prose only restates the view and never says who is over or under budget.
- **sonnet-5.5 / chat / budget-vs-actual**
  - faithfulness 3: The view's figures, percentages and totals are correct, but the prose wrongly says Engineering ($68,400) is the biggest overrun in dollars, when Marketing ($78,700) is.
- **gemini-4-hydrogen / chat / email-volume**
  - clarity 3: The prose leaves out the takeaways (Nov 25 peak of 102, weekend lows under 15), and 21 full ISO date labels clutter the axis.
- **sonnet-5.5 / chat / email-volume**
  - faithfulness 2: The prose says 218 emails were sent, but the data and facts total 211. The 'workday 55–80' range also leaves out days like 49, 91 and 102.
- **sonnet-5.5 / session / email-volume**
  - decode: view is missing "widgets"
  - faithfulness 3: Says sent totalled 212, but the data sums to 211. Daily values, the 1,053 total, weekly sums and peak/low days are all correct.
- **gemini-4-hydrogen / chat / hiring-funnel**
  - component 3: A bar chart in stage order fits a funnel, but there are no stats for the overall conversion (1.4%) or the biggest drops.
  - clarity 3: The chart is clearly labeled, but the prose only restates the title and gives no takeaway about where candidates are lost.
- **gemini-4-hydrogen / session / hiring-funnel**
  - component 3: The bar chart in stage order suits a funnel, but there's no stats widget for the 1.4% overall conversion or the biggest drop.
  - clarity 3: The chart is clearly labelled, but the prose only says where the data came from and doesn't point out the drop-offs.
- **gpt-6-astra / chat / hiring-funnel**
  - component 3: An ordered bar chart works for the funnel, but there are no stats for the 1.4% overall conversion or the biggest drop-off points.
  - faithfulness 3: All six stage counts are correct and in order, but it leaves out the required facts: 3 of 214 (1.4%), the 128-candidate (60%) first drop, and the 71% drop from Onsite to Offer.
  - clarity 3: The chart is clean and well labelled, but with no prose or stats it gives no takeaway. The reader has to work out the conversion rates and bottlenecks alone.
- **gpt-6-astra / session / hiring-funnel**
  - component 3: The ordered bar chart fits the funnel, but there are no stats for the 1.4% overall conversion or the biggest drop.
  - faithfulness 3: All six stage counts are correct, but it leaves out the 3 of 214 (1.4%) result, the 128-candidate (60%) drop and the 71% Onsite→Offer drop.
  - clarity 3: The chart is clearly labelled, but the prose only repeats the title and gives no takeaway about where candidates fall off.
- **opus-5.5 / session / hiring-funnel**
  - component 3: The stage bar chart fits, but there are no stat tiles. The headline 1.4% and the stage conversion rates are in a markdown table in the prose instead of a stats widget.
  - faithfulness 3: Counts and rates are correct. But the claim that counts show current stage, not everyone who passed through, is not in the data. It also leaves out the biggest loss: 128 candidates (60%) dropped from Applied to Recruiter screen.
  - clarity 3: The takeaway is clear (Onsite to Offer is the weak step), but LaTeX fractions in the table and prose make it hard to scan.
- **sonnet-5.5 / chat / hiring-funnel**
  - clarity 3: The LaTeX fraction may not render, the closing note about lookups is confusing, and the table repeats the chart's counts.
- **sonnet-5.5 / session / hiring-funnel**
  - component 3: A bar chart suits the funnel, but there's no stats widget for the 1.4% overall rate or the key drops. Instead the prose repeats the chart's counts in a markdown table.
  - clarity 3: LaTeX $$ markup in the table cells and the overall rate clutters the text and may not render. The table also repeats the chart, though the bullet takeaways are clear.
- **gemini-4-hydrogen / chat / incident-timeline**
  - clarity 3: The timeline is clean, but the prose only restates the cause. It skips the takeaway: about 39 minutes of impact, ~1,140 failed checkouts and the follow-up.
- **gpt-6-astra / session / incident-timeline**
  - faithfulness 3: Times and figures are correct, but it leaves out Tom Becker as incident commander, Marcus Reyes as follow-up owner and the ~39 minutes of impact.
- **opus-5.5 / chat / incident-timeline**
  - expected widget missed: used no view
  - component 2: No view. A timestamped incident sequence calls for a timeline widget and a callout for impact and follow-up, but it was all left as a prose list.
  - faithfulness 3: Timestamps, names and the 1,140 failures are right, but impact is given as about 40 and then 41 minutes, not the stated ~39 minutes.
  - clarity 3: The timeline list reads easily, but the LaTeX formula adds clutter and the 40 vs 41 minute figures are confusing.
- **opus-5.5 / session / incident-timeline**
  - expected widget missed: used no view
  - component 3: There's no timeline or callout widget. The bulleted timeline in prose works, but a timeline widget plus an impact or follow-up callout would fit this incident better.
- **sonnet-5.5 / chat / incident-timeline**
  - expected widget missed: used no view
  - component 2: There is no view at all. A sequence of timestamped events needs a timeline, and the impact and follow-up should go in a callout. The bullet list only half covers this.
- **sonnet-5.5 / session / incident-timeline**
  - expected widget missed: used no view
  - component 2: The incident sequence calls for a timeline widget, with a callout for impact and follow-up, but it's only a markdown bullet list.
- **gemini-4-hydrogen / chat / launch-plan**
  - expected widget missed: used no view
  - component 2: There is no view. A launch plan calls for a steps widget, and here the phases are only a markdown list and table inside the prose.
  - clarity 3: The same items appear three times (done list, owner table, phased plan), so the answer is long and slow to scan, though the blocked SDK risk is called out.
- **gemini-4-hydrogen / session / launch-plan**
  - expected widget missed: used no view
  - component 2: The ask is for a launch plan with owners and status, which fits a steps view, but the answer gives only markdown prose.
- **gpt-6-astra / chat / launch-plan**
  - expected widget missed: used md, timeline
  - clarity 3: The done / committed / proposed split is clear, but timeline entries are wordy, and the many proposed roles and caveats make it hard to scan.
- **gpt-6-astra / session / launch-plan**
  - expected widget missed: used md, cards
  - component 2: The whole plan sits in one long markdown block (table plus numbered list) where a steps widget was needed; the cards widget adds little.
  - clarity 3: The done/who/plan sections help, but the text is dense and heavily hedged, so the plan is hard to scan at a glance.
- **opus-5.5 / chat / launch-plan**
  - expected widget missed: used no view
  - component 3: This launch plan should have used a steps widget. The answer has no view; the timeline is only a markdown numbered list, with markdown tables for status.
- **opus-5.5 / session / launch-plan**
  - expected widget missed: used no view
  - component 3: No steps widget for the launch plan; a markdown table and numbered list work, but a structured steps view was the right fit.
- **sonnet-5.5 / chat / launch-plan**
  - expected widget missed: used no view
  - component 3: No steps view for a launch plan; the markdown headers and table stand in for one and work fine.
- **sonnet-5.5 / session / launch-plan**
  - expected widget missed: used no view
  - component 3: No view; a launch plan with owners and statuses calls for a steps widget. The markdown tables only partly make up for it.
- **gemini-4-hydrogen / chat / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick a slot, which calls for a choices widget, but the slots are given only as a prose list.
- **gemini-4-hydrogen / session / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one slot, so a choices widget was the right fit. A prose bullet list asks for a typed reply instead of offering a one-click pick.
- **gpt-6-astra / chat / meeting-time**
  - expected widget missed: used no view
  - component 1: There is no choices widget, even though the user has to pick one of three slots before an invite goes out.
  - faithfulness 3: The Mon Dec 7 10:00–10:45 ET slot is correct, but the Tue and Thu slots and the note that Marcus is away Wednesday were left out.
  - clarity 3: It is short and easy to read, but offering only one option hides the user's real choice.
- **gpt-6-astra / session / meeting-time**
  - expected widget missed: used no view
  - component 1: There is no choices widget, even though the user has to pick one of three slots before an invite can go out. The answer gives a single sentence instead.
  - faithfulness 2: The Monday slot is correct, but the Tue 14:30 and Thu 11:00 slots are missing, and so is the note that Marcus is away Wednesday.
  - clarity 3: It is short and easy to read, but it suggests Monday is the only option and never asks the user to choose.
- **opus-5.5 / chat / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick a slot, so a choices widget was needed. A markdown table of options in the prose isn't something they can select from.
- **opus-5.5 / session / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick a slot, but the three options are a prose list instead of a choices widget they could click.
- **sonnet-5.5 / chat / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one of three slots, which calls for a choices widget. The answer used a markdown table in prose with no view.
  - clarity 3: The table is easy to read and gives a recommendation, but long hedging about the date and the query buries the next step.
- **sonnet-5.5 / session / meeting-time**
  - expected widget missed: used no view
  - component 2: The user has to pick one of three slots, which calls for a choices widget. The answer used a numbered prose list and showed no view.
  - clarity 3: Long caveats bury the slots. The opening line contradicts itself: it says the slots will wait for verification, then gives them anyway. Even so, the slots are formatted clearly and the answer ends with a clear request.
- **opus-5.5 / chat / mrr-trend**
  - clarity 3: The takeaway comes first and is clear, but the axis labels are raw ISO dates, and display LaTeX for simple numbers like 2.5× makes the prose cluttered.
- **sonnet-5.5 / session / mrr-trend**
  - expected widget missed: used no view
  - component 2: There is no line chart of the 12-month MRR trend against the goal and no stat tiles for current MRR or the gap. Only a small markdown table is shown.
  - clarity 3: The headline takeaway is strong, but stray LaTeX math ($$ 550.0 - 516.8 $$) clutters the text. Readers also have to picture the trend from prose because there's no chart.
- **gemini-4-hydrogen / chat / okr-progress**
  - decode: view.widgets[0] is missing "type"
  - expected widget missed: used chart
  - component 3: The bar chart of progress works, but the start/current/target/owner details belong in a table and sit in long prose bullets instead. There are no headline stats or next steps.
  - clarity 3: The opening takeaway is good, but the prose is cluttered with LaTeX math notation, and the chart is unsorted with no 100% reference line.
- **gemini-4-hydrogen / session / okr-progress**
  - expected widget missed: used chart, md
  - component 3: A bar chart of progress works, but there are no headline stats, the tables are crammed into markdown and there are no next-step widgets.
  - clarity 3: The tables are clear, but the prose gives no takeaway: it never says that crash-free sessions beat target or that eNPS is furthest behind.
- **gpt-6-astra / chat / okr-progress**
  - expected widget missed: used no view
  - component 3: No view: a markdown table carries the KRs, but there are no stat tiles for headline progress and no steps widget for the recommended focus.
- **gpt-6-astra / session / okr-progress**
  - expected widget missed: used md, chart
  - component 3: The bar chart works for comparing KRs, but there is no table of start, current, target and owner, no headline stats, and the focus actions are prose instead of steps.
  - faithfulness 3: Crash-free sessions are capped at 100% instead of the 110% in the facts, and "Q4 2026" doesn't appear in the data. The other values and rollups are correct.
- **opus-5.5 / chat / okr-progress**
  - expected widget missed: used chart
  - component 3: The bar chart works for comparing progress across KRs. But the main table is in prose instead of a table widget, the 62% headline isn't shown as a stat, and the focus areas aren't laid out as steps.
- **opus-5.5 / session / okr-progress**
  - expected widget missed: used no view
  - component 3: A markdown table in the prose does the job, but there are no stat widgets for the headline numbers and no steps for the at-risk actions.
- **sonnet-5.5 / chat / okr-progress**
  - expected widget missed: used no view
  - component 3: There is no view: the grouped KR table sits in prose markdown, with no stats for the headline objectives and no steps for the risks.
  - clarity 3: The grouping and risk list are useful, but the $$ LaTeX in the table cells will clutter the rendering, and the closing hedges about the source and timing undercut the takeaway.
- **sonnet-5.5 / session / okr-progress**
  - expected widget missed: used no view
  - component 2: There is no view: a markdown table stands in for the table widget, and there are no stat tiles for the objective rollups and no steps widget for the focus list.
  - clarity 3: The structure and takeaways are good, but the $$..\%$$ display-math syntax in the table cells will render poorly and clutters the table.
- **gemini-4-hydrogen / chat / pipeline-by-stage**
  - component 3: The bar chart by stage fits, but there are no stat tiles for the open and total figures, and the deal list is long markdown instead of a table.
  - clarity 3: The prose repeats the chart's stage totals in a long list and never points out the takeaway that Saltmarsh Bank is the largest deal.
- **gemini-4-hydrogen / session / pipeline-by-stage**
  - component 3: The bar chart fits the stage breakdown, but the deal details are a long markdown list where a table belongs, and the open pipeline total isn't shown as a stat.
- **gpt-6-astra / chat / pipeline-by-stage**
  - component 3: The bar chart by stage fits the ask. But the headline totals are buried in markdown when stat tiles would suit them, and the deal breakdown is a bullet list where a table would work better.
  - faithfulness 3: The counts and totals are correct, including the $718,000 open pipeline, but every amount is missing the $ sign and the view says the currency is unknown. Saltmarsh Bank is never called out as the largest deal.
- **gpt-6-astra / session / pipeline-by-stage**
  - component 3: The bar chart by stage fits the question. But the headline totals are in markdown instead of stat widgets, and there is no table listing the deals.
  - faithfulness 3: Stage counts and totals are correct, including the $718,000 open total. But the $ is dropped and replaced with a 'currency not specified' note, and the largest deal (Saltmarsh Bank, $210,000) is missing.
  - clarity 3: Stages are in a logical order with deal counts in the labels. But the values carry no currency, and the closing prose just restates the view instead of giving a takeaway.
- **opus-5.5 / session / pipeline-by-stage**
  - expected widget missed: used no view
  - component 2: No view: a by-stage breakdown calls for a bar chart and stat tiles, but everything is in a prose markdown table.
  - clarity 3: The useful takeaways get lost in a crowded per-deal table column and an unnecessary LaTeX formula block.
- **sonnet-5.5 / chat / pipeline-by-stage**
  - expected widget missed: used no view
  - component 2: No view at all. A markdown table stands in for the table, but there's no stage-value chart and no stats for the open and closed-won totals.
- **sonnet-5.5 / session / pipeline-by-stage**
  - expected widget missed: used no view
  - component 2: There's no view at all. A by-stage pipeline calls for a bar chart and stat tiles, but everything is packed into a markdown table inside the prose.
- **gemini-4-hydrogen / chat / spend-by-month**
  - clarity 3: The chart is well labelled, but the prose only repeats what the chart shows and skips the $11,618.28 total, the October peak and the September dip.
- **gpt-6-astra / chat / spend-by-month**
  - clarity 3: The axis has no currency formatting, the source note has an empty document name, and there is no takeaway such as October being the peak.
- **gpt-6-astra / session / spend-by-month**
  - clarity 3: The chart has no currency formatting, and the prose gives no takeaway such as the October peak, the September dip or the total.
- **opus-5.5 / chat / spend-by-month**
  - clarity 3: The chart is clean and labeled, but the table repeats every number and leaves June's driver blank despite a $642.18 Northwind Air charge.
- **opus-5.5 / session / spend-by-month**
  - clarity 3: The prose uses LaTeX math markup ($$…$$, {,}) for amounts, which clutters it and may not render; the chart itself is clean and clearly labeled.
- **sonnet-5.5 / chat / spend-by-month**
  - clarity 3: The chart is clear and well labelled, but the total, the peak and the low each appear in the md widget, the prose and the table.
- **sonnet-5.5 / session / spend-by-month**
  - decode: view is missing "widgets"
  - clarity 3: The table repeating the chart adds clutter, the axis labels use raw 2026-06 style dates, and "The chart is above" is filler.
- **gemini-4-hydrogen / chat / ticket-categories**
  - clarity 3: The chart is clean and well ordered, but the prose only restates the title and never says Billing leads at about a third of tickets.
- **gemini-4-hydrogen / session / ticket-categories**
  - clarity 3: The chart is sorted and clearly titled, but the prose only names the data source and never says that Billing leads.
- **opus-5.5 / chat / ticket-categories**
  - clarity 3: The table repeats the chart and the LaTeX sum adds clutter, though the 72% and 1.5× takeaways are useful.
- **sonnet-5.5 / chat / ticket-categories**
  - clarity 3: The table and bullets repeat the chart, and the long caveat about the data source clutters the takeaway.
- **sonnet-5.5 / session / ticket-categories**
  - expected widget missed: used no view
  - component 3: There is no view, only a markdown table. A category breakdown calls for a bar chart plus a stat for the 443 total.
- **gemini-4-hydrogen / chat / top-customers**
  - clarity 3: The chart and table are clean and well ordered, but the prose only repeats the title and gives no takeaway, such as the 92% revenue concentration.
- **gemini-4-hydrogen / session / top-customers**
  - clarity 3: The chart and table are clean and well labeled, but the prose only says what was done and gives no takeaway such as the 92% concentration or the Enterprise lead.
- **gpt-6-astra / chat / top-customers**
  - component 3: The ranked bar chart suits the data, but there is no table, so each customer's segment and exact revenue are hard to read.
  - faithfulness 3: All 10 names and values are correct, but it leaves out segments and the $2,191,750 total (92%), and wrongly says no currency is known when the facts use $.
  - clarity 3: The bars have no currency labels, and the note only repeats the top 3 instead of the key point that the top 10 bring in 92% of revenue.
- **gpt-6-astra / session / top-customers**
  - expected widget missed: used md
  - component 2: A markdown table stands in for a real table widget, and there's no bar chart, which would make the revenue concentration easy to see.
  - faithfulness 3: All ten names, ranks and amounts are correct, but it drops the $ units (and claims no currency was given), the segments, and the $2,191,750 / 92% total share.
  - clarity 3: It's ordered and readable, but the amounts have no currency, and the prose only repeats the title without giving the takeaway (top 10 = 92%, the top 3 are Enterprise).
- **opus-5.5 / chat / top-customers**
  - expected widget missed: used no view
  - component 3: The ranked list is a markdown table inside the prose rather than a table widget, and there's no bar chart to show how concentrated the revenue is.
- **opus-5.5 / session / top-customers**
  - expected widget missed: used no view
  - component 3: A markdown table in the prose works for the ranking, but there is no real table or bar chart widget to show the revenue gaps between customers.
  - clarity 3: The table is ordered and clean, but the LaTeX ($$\frac...$$) for the total is cluttered and may show up as raw markup.
- **sonnet-5.5 / chat / top-customers**
  - expected widget missed: used no view
  - component 3: A ranked list fits a table, but the answer used a markdown table in the prose instead of a table or bar chart widget.
  - clarity 3: The table reads clearly, but the $$...$$ math blocks garble the totals and the long caveat about the source pushes out the 92% concentration takeaway.
- **sonnet-5.5 / session / top-customers**
  - expected widget missed: used no view
  - component 3: No view at all. A markdown table in the prose stands in for a table widget, and there's no bar chart to show the drop-off in revenue.
  - clarity 3: The table is clean and in rank order. But the totals use LaTeX $$ display math, so they show as block equations without currency signs, and it leaves out the useful takeaway that these 10 bring in 92% of revenue.
- **gemini-4-hydrogen / chat / vendor-compare**
  - expected widget missed: used no view
  - component 3: No view was shown. A three-vendor decision calls for a comparison widget or a table view, and here the table is buried as markdown inside the prose.
  - clarity 3: The recommendation comes first, which helps, but LaTeX $$ math in every table cell and the vendor emails make the table cluttered and may not render properly.
- **gemini-4-hydrogen / session / vendor-compare**
  - expected widget missed: used chart
  - component 3: The only widget is a cost bar chart. The side-by-side vendor comparison, which is the main decision aid, sits in a markdown table instead of a comparison or table widget.
  - clarity 3: The pick is stated up front, but raw LaTeX math ($$ 48 \times 9 = 432 $$) clutters the table and bullets. The contact-email row adds noise, and benefits administration is missing from the table.
- **gpt-6-astra / chat / vendor-compare**
  - expected widget missed: used md, chart
  - component 3: The cost bar chart fits, but the vendor attributes are packed into markdown bullets when a comparison or table widget was the natural choice.
- **gpt-6-astra / session / vendor-compare**
  - expected widget missed: used md
  - component 2: Everything is in markdown blocks, with the table embedded in markdown text. A vendor decision like this needed a comparison widget plus a real table widget.
  - clarity 3: The recommendation comes first and is clear. But dollar amounts are wrapped in LaTeX $$ \$432 $$ syntax that will likely render badly, and the long sections on checks and integrations bury the comparison.
- **opus-5.5 / chat / vendor-compare**
  - expected widget missed: used no view
  - component 3: The answer shows no view. The comparison lives in a markdown table in the prose, where a comparison widget with the recommendation highlighted would have fit better.
- **opus-5.5 / session / vendor-compare**
  - expected widget missed: used no view
  - component 3: No view was rendered. A prose markdown table does the job, but a comparison widget fits a vendor decision better, and the LaTeX block adds nothing.
- **sonnet-5.5 / chat / vendor-compare**
  - expected widget missed: used no view
  - component 3: No view was rendered. A markdown table stands in for the expected comparison and table widgets, so it works but doesn't use the structured view.
- **sonnet-5.5 / session / vendor-compare**
  - expected widget missed: used no view
  - component 3: There is no comparison or table widget. A markdown table in the prose does the job, but a three-vendor decision calls for a structured comparison view.
- **gemini-4-hydrogen / chat / week-summary**
  - clarity 3: The timeline mixes 14 meetings, emails and tasks and is cluttered. The prose only restates the date and gives no takeaway, such as the Orion reply due Dec 2.
- **gemini-4-hydrogen / session / week-summary**
  - component 3: The events widget suits the meetings, but the counts are in markdown instead of stats. There is no callout or steps for the urgent replies, and it leans on four plain lists.
  - clarity 3: Open tasks and replies don't show their due dates or put the most urgent first. The closing prose only restates the view and gives no takeaway.
- **gpt-6-astra / chat / week-summary**
  - component 3: There's no stats row for the counts (6 meetings, 5 threads, 3 done, 3 open), the three replies aren't in a callout, and the open tasks are a markdown list instead of steps.
  - clarity 3: There are no headline numbers to scan, the events title adds a hedge that only clutters it, and the email reply needs are buried inside task bullets.
- **gpt-6-astra / session / week-summary**
  - component 3: The events list and the completed-task list fit well. But there is no stats row for the headline counts, and the three replies-needed items sit in markdown instead of a callout or steps.
- **opus-5.5 / chat / week-summary**
  - expected widget missed: used no view
  - component 2: No view at all: the counts belong in stat tiles, the meetings in a timeline and the open replies in steps, but everything is markdown prose and a table.
- **opus-5.5 / session / week-summary**
  - expected widget missed: used no view
  - component 2: No view at all. A week summary needs stats for the counts, a timeline for the meetings and steps or a callout for the three open items.
- **sonnet-5.5 / chat / week-summary**
  - expected widget missed: used no view
  - component 2: No view at all for a week summary that calls for headline stats, a meeting timeline, and steps for open tasks. It's all prose lists.
- **sonnet-5.5 / session / week-summary**
  - component 3: The events and email list fit, but there are no stats for the 6/5/3/3 counts and no callout for the three replies due. Done and open tasks are mixed in one plain list instead of steps.
  - clarity 3: The prose mostly repeats the view instead of adding a takeaway. The tasks list doesn't split done from open or sort by due date, so it's hard to scan.
