# Billing Lab

A local workspace for reviewing the real Billing settings, Usage settings,
Team settings members, credit purchase, Auto-Reload, usage-limit UI, and the
warning before joining a team, with deterministic fixtures.
It runs without signing in, a local backend, or Stripe credentials.

From `apps/web`:

```sh
bun run dev:billing
```

Open `/billing-lab.html` on the URL printed by Vite. If another worktree uses the
default port, choose a free one with `PORT=3003 bun run dev:billing`.
`MACRO_DEV_HTTPS=false` uses HTTP. You can also open the lab from a local app's
**Settings → Usage → Developer tools → Open Billing Lab**.

## Try Max → Pro

1. Select **Max → Pro at renewal** to start with a scheduled downgrade.
2. Max and its included usage stay active. Billing shows the scheduled Pro
   downgrade and its effective date.
3. Switch to the Usage preview to inspect the current allowance, or choose
   **Keep Max plan** in Billing to cancel the downgrade without resetting usage.
4. Reset the scenario if you canceled, then choose **Advance to renewal**.
   The plan becomes Pro and included usage
   resets; prepaid credits carry over.

**Max → Pro at renewal** starts with the downgrade already scheduled. The
timeline exposes the same state and also offers **Cancel scheduled change**.

## Other states and actions

The 27 presets cover Free/Pro/Max (Business shares Max's code paths), a Pro
trial, a scheduled cancellation, exhausted
allowances, prepaid credits, paused reloads, spending limits, payment failures,
team members and owners, seat changes, a team on a Pro trial, joining a team,
an agent account with no Macro AI, unlimited access,
loading, errors, and pre-launch UI.
Controls advance time, change the usage percentage and credit balance, and
open the actual usage-limit dialog. **Fail the next billing request** injects
one request failure so the existing error and retry UI can be reviewed.

Purchases and payment management open an explicitly simulated flow. Choose
**Complete simulation** to apply its fixture transition, or cancel. Automatic
reload settings update the fixture; the lab does not run automatic charges or
meter AI requests. **Reset** restores the selected preset. **Copy scenario
link** shares the preset, not subsequent edits; refresh also restores it.

## Monthly reload limit notice

Choose **Monthly reload limit reached**. The lab opens Usage with a $50 monthly
cap already spent. The shared notice banner puts the amount in its title and
the reset date on the right. Try both full width and compact layout.

**Adjust limit** opens the real Auto-Reload dialog. Raising the cap clears the
notice while keeping this month's spend. **Add credits** opens the real purchase
dialog; manually purchased credits do not change auto-reload spend. Advancing
into November resets reload spend. Reload budgets use UTC calendar months,
independently of subscription renewal.

Live settings use the same banner with authoritative monthly reload commitments
and reset facts from the API. Paid and pending reloads, plus failed invoices that
can still collect, consume the cap; manual credit purchases do not. The notice
also appears when the remaining cap cannot fund the $0.50 minimum reload.
A limit-reached state does not imply existing credits or the included allowance
are exhausted. Older backends without budget facts show no cap notice.

## Upgrade a free team

Choose **Free team owner upgrading**. The owner of a free team of four sees
the plan cards with `per seat / month` prices and the note that the upgrade
covers the whole team. **Get Pro** (or Business or Max, after the billing-cycle
dialog) opens the simulated checkout, which lists the seats it buys: one per
member, as Stripe Checkout shows the quantity in the live app. **Complete
simulation** moves the whole team to that plan.

## Team settings: change a member's seat

A team owner's scenarios (**Mixed-plan team owner**, the other team-owner
presets, **Free team owner upgrading**, **Team owner changing seats**, **Team
on a Pro trial**) add a
**Team settings** preview: the real Members rows, ⋯ menus and Remove
confirmation (`TeamMemberRoster` in `settings/TeamMembers.tsx`) over the lab's
roster of four. The team's invites, agent teammates and invite settings are
left out. **Team settings** links in Billing open it too.

Choose **Team owner changing seats**. Northwind bills four seats: the owner on
Max, an admin on Business, a member on Max already moving to Pro at renewal
(**Pro at renewal** on the row), and a member on Pro.

1. Open a member's ⋯ and pick a higher plan, then confirm (see **Raise a
   seat** below). The seat moves at once; the event history shows the
   prorated difference charged to the team's card now. The live app charges
   the card on file without a checkout, so the lab opens no payment dialog.
2. Pick a lower plan. The row shows **<plan> at renewal** and keeps its plan;
   **Keep <plan>** in the ⋯ cancels the change. **Advance to renewal** applies it.
3. **Remove from team** asks to confirm, then drops the row; the event history
   shows the unused time credited to the team's balance for the next invoice.
4. Billing's seat line (`4 users • …`) and the Usage seat count follow the
   roster. The owner's own row is their Billing plan: raising it is an upgrade,
   lowering it schedules a downgrade.

On a free team the rows carry no seat plans; Remove and role changes still
work. Amounts are fixture math over the lab's fixed prices; Stripe computes
the real ones. Adding a member to a paid team (not simulated) charges the
prorated rest of the period; on a trialing team the seat joins the trial,
and a first seat above Pro ends it. **Fail the next billing request** makes the
next seat change or removal fail, as a request error would.

## Raise a seat

Raising a seat asks first, in the same dialog live Team settings shows
(`seatRaiseConfirmation` in `settings/plan-raise.tsx`, opened by
`TeamMemberRoster`). On **Team owner changing seats**, a raise reads **Move
<name> to <plan>?**: the team's card is charged today for the prorated
difference, the seat's per-seat price from the next renewal (Nov 1), and
moving it back down later waits for renewal and isn't refunded. **Cancel**
changes nothing; a lower plan asks nothing.

**Team on a Pro trial** opens Team settings for Northwind's four Pro seats in
their free trial. The first seat raised above Pro shows **This ends the team's
free trial** instead: confirming ends the trial, restarts the billing period
today and charges every seat at full price, as the event history shows. A
second raise only prorates. In Billing, the owner's **Upgrade to Business** or
**Upgrade to Max** card notes that it ends the team's trial and asks first
too. **Pro trial, upgrading** shows the solo version: **Upgrading ends your
free trial**, charging the plan's full price today. **Advance to renewal**
ends a trial that was never upgraded.

## Joining a team with a personal plan

Choose **Joining a team with Pro**. The **Team invite** preview is the invite
link's page. **Join Team** shows the warning the app shows before every join
when the person pays for a personal plan: joining ends it and refunds the
unused time (a plan still in its free trial just ends); a paid team pays for
their seat, and on a free team they become free. The app can't tell whether
the team pays before joining, so the copy covers both. **Join team** joins
and opens Billing as a member; **Cancel** keeps the plan. Under **Invitation**
in the controls, choose whether Northwind pays for its members to see either
outcome. **Free team member** shows a free team's member, who gets a note
instead of plan cards: only the owner can upgrade.

## Team credit controls

The **Teams** group opens directly to Usage settings. **Mixed-plan team owner**
starts with a shared $25 credit balance and automatic reload enabled for four
seats (one Max, three Pro). Use **Add more** to purchase shared credits, or
**Automatic reload** to configure the minimum balance, target balance, monthly
spending cap, and payment method through the real application dialogs.
The section is labeled **Team Usage Credits** with “Credits are shared by your
entire team.” Purchase and auto-reload dialogs repeat the shared-team scope.

Try **Team credits exhausted**, **Team reload paused**, and **Team monthly reload
limit** to review empty-balance, payment-recovery, and cap-reached states. Complete
the simulated payment-method flow and save reload settings to test recovery.
Manual purchases increase the shared balance without consuming the reload cap.
Request failures and calendar-month resets work for these scenarios too.

Owners use **Settings → Usage** for shared credit controls in the live app;
Team settings manages seats. The included-usage meter is always the viewer's
own seat allowance, not a pooled team allowance. **Team-paid Max member** shows
the team-managed notice without the balance, purchase, or reload controls.
The lab simulates one viewer at a time; it does not meter other members' AI
activity or run automatic charges. Its fixture budget follows the same decoder
and cap status used by live Usage settings.

## Boundaries

Billing and Usage views receive injected capabilities, and Team settings' rows
receive the lab's roster and actions as props. The lab uses the same
usage-summary decoder as the app, with no login, remote mutations, or hosted
payment navigation. The member rows' avatars mount the app's user and inbox
providers signed out, so those reads stay off; the avatars' one profile-picture
read fails signed out and they show initials. Team-settings navigation from a
scenario without a roster is recorded locally.

The simulator's allowances and transitions are UI fixtures, not a billing
policy test or production price catalog. Backend and Stripe integration tests
remain responsible for real entitlement changes, invoices, proration, and
webhook handling.

The standalone HTML entry is excluded from Vite's production build inputs.
Rendering additionally requires `import.meta.hot`, the app's local-only gate.

Run fixture and action tests from `apps/web`:

```sh
just test src/features/billing-lab
```
