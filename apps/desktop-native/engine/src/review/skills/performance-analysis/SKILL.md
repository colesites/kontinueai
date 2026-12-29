---
name: performance-analysis
description: Work that grows with real data, leaks and needless rendering.
---

# Performance analysis

Find changes that make the product noticeably slower or heavier for real users.

## Checklist

### Data
- A query or request inside a loop (N+1)
- Loading everything to use a few
- Nested loops over lists that grow

### Interface
- State high in the tree changing on every key press or frame
- New objects or functions defeating memoized children
- Long lists without windowing, layout read and written in turn

### Resources
- Listeners, timers, subscriptions and handles never released
- Caches without a limit
- Blocking work on a request or main thread

### Network
- Requests in sequence that could run together
- Missing cancellation, repeated identical requests

## Method

1. Decide how large the data really gets; look for limits and pagination.
2. Count how often the changed code runs per action.
3. Check that what is set up is torn down on every path.

## Findings

- Say how the cost grows and at what size it hurts.
- No micro-optimizations.
