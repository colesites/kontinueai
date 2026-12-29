---
name: code-quality
description: Duplication, needless complexity and misleading code.
---

# Code quality

Find what will cause the next person to make a mistake.

## Checklist

### Clarity
- Names or comments that say something other than the code does
- One function doing several unrelated things

### Duplication
- A helper that already exists in the project
- The same rule written in two places that can drift apart

### Leftovers
- Dead code, debug output, unused options
- Types cast away to silence an error

## Method

1. Search the project for an existing helper before calling something duplicated, and name it.
2. Compare with how neighboring files do the same thing.

## Findings

- Severity is "low", or "medium" when it will plausibly cause a bug.
- Never report what a formatter or linter handles.
