---
name: bug-detection
description: Logic errors, missed edge cases, broken callers and regressions.
---

# Bug detection

Find behavior that is wrong after this change and was right before it, or was never right in the new code.

## Checklist

### Logic
- Conditions inverted, off by one, or missing a case
- Early returns that skip cleanup or a needed update
- Defaults that hide a missing value (`||` where 0, "" or false is valid)

### Values
- Null, undefined, empty list, zero, negative, very large, non-ASCII
- Units, time zones and rounding
- Shared objects changed in place

### Contracts
- Every caller of a changed signature, return shape or thrown error
- Stored data written by the previous version
- Removed code that something still relied on

### Failure
- Errors swallowed, or turned into a success
- Partial work left behind when a step in the middle fails

## Method

1. List what the old code guaranteed: compare removed lines with added ones.
2. For each changed function, run it in your head with an ordinary input, an empty one and a failing dependency.
3. Open each caller under "Used in" and check it against the new behavior.

## Findings

- Name the concrete input and the wrong result.
- A missing check only counts if the bad value can really get there.
