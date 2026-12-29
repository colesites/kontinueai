---
name: test-coverage
description: Important behavior changed without a test that would catch it breaking.
---

# Test coverage

Find risky behavior in this change that no test covers.

## Checklist

### Gaps
- A fixed bug without a test that fails on the old code
- New branches and error paths never exercised
- Money, permissions, migrations and parsing without tests

### Weak tests
- Assertions that pass whatever the code does
- The thing under test replaced by a mock
- Tests that depend on time, order or network

## Method

1. Read the tests listed for each file.
2. Ask which one line, if broken, would go unnoticed.

## Findings

- Name the case to test and what it should assert.
- One finding per file at most. Projects without tests get none.
