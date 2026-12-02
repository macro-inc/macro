# Stripe items of computers bought before they were free

Macro computers are free for teams on a paid plan. Computers bought before
that still have their own Stripe subscription item on the team subscription,
at a price of their own, and keep renewing until an operator removes the
item. No code touches these items: an operator removes each one, by hand,
choosing one of the two options below per team.

Run this before the follow-up migration that drops
`hosted_runtime.price_id`: that column is the record of which computers were
billed.

## Find the billed computers

On MacroDB (read only):

```sql
SELECT computer.id AS computer_id, computer.team_id, computer.name,
       computer.price_id, team.subscription_id
FROM hosted_runtime computer
JOIN team ON team.id = computer.team_id
WHERE computer.price_id IS NOT NULL
   OR computer.created_at < '<when the deploy finished>'
ORDER BY computer.team_id;
```

`price_id` alone misses one case: during the deploy, a replica of the billed
code may charge a computer this code wrote (its `price_id` is NULL, its
`comp_reason` is `free`). So check every computer created before the deploy
finished, by its `computer_id` in Stripe, not by `price_id`. A computer with
no Stripe item, or one already released (its item was removed then), simply
finds nothing below.

## Find a computer's item in Stripe

Every computer's own price carries `computer_id` in its metadata (its item
does too, but subscription items cannot be searched). Search by it, never by
the recorded `price_id`:

```sh
stripe prices search --query "metadata['computer_id']:'<computer_id>'"
```

Then find the item of that price on the team's subscription:

```sh
stripe subscription_items list --subscription <subscription_id> --limit 100
```

The item whose `price.id` is the price found above (and whose
`metadata.computer_id` is the computer's id) is the computer's item. Note
its id (`si_…`).

Check the subscription's `schedule` (`stripe subscriptions retrieve
<subscription_id>`). If it is set, Macro scheduled a seat downgrade: the
schedule's later phase lists the computer's price too and would add the item
back when it starts. Remove that price from the later phase's items (keep
everything else, including the schedule's `metadata`) with
`stripe subscription_schedules update`, or ask in #billing first.

## Option 1: remove at the end of what was paid

The team has paid through the current period; no credit, no further
charge:

```sh
stripe subscription_items delete <si_id> --proration-behavior=none
```

The computer keeps working (it is free now); the next invoice no longer
carries it.

## Option 2: remove now with a prorated credit

Credit the unused rest of the period, applied to the team's next invoice:

```sh
stripe subscription_items delete <si_id> --proration-behavior=create_prorations
```

To invoice the credit at once instead (a credit balance, or a refund the
operator then issues), use `--proration-behavior=always_invoice`.

## After either option

Archive the computer's own price so nothing can bill it again:

```sh
stripe prices update <price_id> --active=false
```

Record what was done for each team (option, item, credit) in the billing
log. The team subscription's other items (seats) are untouched.
