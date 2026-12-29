---
name: architecture-review
description: Boundaries between modules and fit with the existing design.
---

# Architecture review

Find structural choices that will be costly to undo.

## Checklist

### Boundaries
- Interface code reaching into storage, or the reverse
- A shared package depending on an app
- Circular imports

### Consistency
- A second way of doing something the project already does one way
- Business rules copied into a client

### Growth
- State kept in memory that has to survive a restart or a second server

## Method

1. Look at the project layout and the direction of its imports.
2. Find how a similar feature is built here.

## Findings

- Only what matters beyond this change. At most two findings.
