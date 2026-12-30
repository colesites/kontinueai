---
name: concurrency-review
description: Races, deadlocks and lost updates.
---

# Concurrency review

Find orders of events in which the change goes wrong.

## Checklist

### Async
- State read before an await and used after it
- A late answer replacing a newer one
- Work that goes on after cancel or unmount

### Locks
- Locks held across slow work or an await
- Locks taken in different orders

### Shared state
- Check-then-act on files, rows or counters
- Double submits, retries, two windows or devices

## Method

1. Write down each point where other code can run in between.
2. Build the shortest bad order, step by step.

## Findings

- "why" is that order of events.
