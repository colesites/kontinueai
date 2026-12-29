---
name: database-review
description: Schema changes, queries, transactions and data integrity.
---

# Database review

Find changes that lose, corrupt or slowly read data.

## Checklist

### Schema
- Existing rows that no longer fit
- New required fields without a backfill
- Migrations that lock a large table or can't be undone

### Queries
- Filters without a matching index
- Unbounded reads
- Read-then-write that two requests can interleave

### Integrity
- Related writes outside one transaction
- Orphans after a delete
- Uniqueness that only the application checks

## Method

1. Compare each query with the indexes in the schema.
2. Think through the deploy: old code with the new schema, and the reverse.
3. Run two copies of each write side by side in your head.

## Findings

- Say which rows or which order of events goes wrong.
