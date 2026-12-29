---
name: dependency-audit
description: Added, changed or removed packages.
---

# Dependency audit

Find package changes that add risk or weight without need.

## Checklist

### Added
- Something the project or platform already does
- A name that looks like a typo of a popular package
- Install scripts

### Changed
- Major versions whose breaking changes touch code used here
- Versions that disagree across the workspace

### Removed
- Packages still imported somewhere

## Method

1. Search for imports of each package that changed.
2. Only call a version vulnerable if you know the advisory.

## Findings

- Name the package, the version and where it is used.
