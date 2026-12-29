---
name: api-design
description: Contracts, compatibility and error handling of interfaces others call.
---

# Api design

Find interface changes that break callers or mislead them.

## Checklist

### Compatibility
- Removed or renamed fields, stricter input, a changed default
- Clients already installed that can't update at once

### Errors
- Failures returned as success
- Status codes and messages that send the caller the wrong way

### Behavior
- Retries that repeat a payment or a message
- Lists without a limit or a stable order

## Method

1. List who calls it, including released mobile and desktop versions.
2. Send the old request to the new code in your head.

## Findings

- Name the caller that breaks.
