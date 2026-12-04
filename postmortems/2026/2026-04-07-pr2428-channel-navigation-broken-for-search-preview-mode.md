---
pr: 2428
title: "fix: channel navigation broken for search preview mode"
date: 2026-04-07
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/core/util/compareUtils.ts"
severity: user-facing
source: backfilled
---

# fix: channel navigation broken for search preview mode

[#2428](https://github.com/macro-inc/macro/pull/2428), merged 2026-04-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

macro-cyPWwCCv2JHKXmhbmYKww-channel-navigation-broken-for-search-preview-mode

had to stabilize the featured ids reference

In preview mode, navigating to a new item renders a preview panel that loads data for that    
entity. This data fetch updates the reactive entityPool (from useQuickAccessEntities), which  
triggers the chain:                                                                           
                                                                                              
entityPool updates → localFuzzyResults recomputes → filteredLocalFuzzyResults recomputes →    
featuredIds returns a new array reference (same IDs, different object) → the effect fires → 
focusFirstEntity() resets to index 0

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
