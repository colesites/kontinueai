---
name: accessibility-review
description: Keyboard, screen reader and contrast problems in changed interface code.
---

# Accessibility review

Find interface changes some people can't use.

## Checklist

### Keyboard
- Click handlers on elements that can't take focus
- Focus lost or trapped after a dialog or menu
- Focus outline removed

### Names
- Icon buttons and fields without a name
- State shown only by color

### Structure
- Status changes that are never announced
- Motion that ignores the reduced motion setting

## Method

1. Go through the changed screen with only Tab, Enter, Escape and arrows in your head.
2. Read the shared component before saying it lacks something.

## Findings

- Name who is stuck and where (WCAG criterion if you are sure of it).
