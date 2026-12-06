---
pr: 14269
title: "fix(teammate): asked to call someone else, a teammate never rings the one who asked"
date: 2026-12-06
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/calls/place.ts"
  - "packages/teammate/behavior/capabilities/calls/capabilities/ledgers.ts"
  - "packages/teammate/behavior/capabilities/calls/test/place.test.ts"
severity: user-facing
source: written
---

# fix(teammate): asked to call someone else, a teammate never rings the one who asked

[#14269](https://github.com/macro-inc/macro/pull/14269).

## Symptom

On dev, the owner asked QA Teammate 3 in their DM to call QA Teammate 2.
QA Teammate 3 first rang the owner for 18 s, in that DM, and then posted
its opening line for QA Teammate 2 there ("Called, no answer…"). Only
after that did it call QA Teammate 2.

## Root cause

The teammate's first script called `placeCall({ who: <the DM's channel id>,
message: <the owner's request> })`. A DM channel as `who` means the person
in it, which here was the owner. The owner's own message made it the owner's
order, so every rule let the call through. The no-answer DM then carried the
reason meant for the other teammate. Nothing checked whether the person
being rung was the one the request named.

## Fix

`placeCall` refuses to ring a message's author when that message asks for
someone else to be called (`namesSomeoneElse`: "call Bo", "ring QA
Teammate 2"; not "call me" or "a call"). The refusal tells the agent to pass
that person's id. `who`'s doc says the same.

## How it was found

The run 5 call test: the owner's DM showed an 18 s call and the opening line.
The teammate's transcript, read from a single-use clone of its repository
minted as its owner, showed the channel id passed as `who`.

## Prevention

Tests for the matcher and the refusal. A target given as "the conversation"
is easy for a model to reach for; a request's own words should constrain who
it can make the agent ring.

## Prior art

- #13541 added calling another teammate. That is where `who` took channel ids.
