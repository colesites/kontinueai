# Kode Review: plan

Status: planned, not built yet. Comes after personalization, project instructions, memory, file rewind, remembered permissions and temporary chats.

The workflow:

1. Developer opens a project in Kode.
2. Kode detects changes using Git.
3. Developer clicks **Review Changes**.
4. The review engine collects the Git diff and relevant project context.
5. An AI model reviews the changes.
6. Kode displays findings alongside the actual code.
7. Developer can ask questions, apply fixes, or dismiss findings.

The important part: it should review the changes, not blindly scan the entire codebase every time.

Introduce a Review tab alongside your existing Kode interface in the right sidebar.

Suggested layout:

| Section      | Purpose                             |
| ------------ | ----------------------------------- |
| Overview     | Summary of the changes              |
| Bugs         | Potential bugs and incorrect logic  |
| Security     | Vulnerabilities and unsafe patterns |
| Performance  | Inefficient implementations         |
| Code quality | Maintainability and readability     |
| Suggestions  | Possible improvements               |


Each finding should contain:

- Severity: Critical, High, Medium, Low.
- File and line number.
- What's wrong.
- Why it matters.
- Suggested fix.
- An **Apply Fix** action.


**A. Git diff collection**

Use Git itself to understand what changed.

You should support different review scopes:

- Review all changes.
- Review staged changes.
- Review unstaged changes.
- Review a specific commit.
- Review against a base branch.
- Review a specific file.

Don't just send the output of `git diff` to an LLM.


You need to collect:

- Changed files.
- Added and removed lines.
- Surrounding code.
- Functions and classes affected.
- Related files that depend on the changes.

For example, if someone modifies an authentication function, the reviewer should also inspect where that function is called and how its output is used.


**B. Context engine**

This is what will make your implementation genuinely useful.

Before calling the model, collect:

1. Git diff.
2. Project structure.
3. Relevant source files.
4. Related functions and imports.
5. Existing tests.
6. `AGENTS.md`, `CLAUDE.md` and other project instructions.
7. Relevant package versions and configuration.

You can progressively retrieve context rather than sending the entire project.

CodeRabbit also emphasizes code graphs, repository history, project instructions and relevant dependencies as part of its context engineering.

**C. AI review**

Since Kontinue AI already has model switching and AI Gateway integration, I'd reuse that infrastructure.

The review engine should be model-agnostic.

For example:

- Claude: Deep reasoning and complex code analysis.
- GPT: Bug detection and logic verification.
- Gemini: Large-context repository analysis.
- Other supported models: Additional review options.

I'd initially use one strong reasoning model, then introduce multi-model reviews later.
The model should return structured findings, not conversational prose.

**D. Finding verification**

This is where I'd invest heavily.

One of the biggest problems with AI code reviews is false positives.

You don't want Kode reporting 20 problems when 15 aren't actual problems.

So after the initial review:

1. Check that the referenced file exists.
2. Check that the line actually belongs to the changed code.
3. Verify that the finding is supported by the surrounding implementation.
4. Run relevant static analysis tools.
5. Optionally ask a second model to challenge the finding.
6. Remove findings that cannot be substantiated.

For static analysis, integrate tools such as:

- ESLint
- TypeScript compiler
- Ruff
- Semgrep
- Gitleaks

Don't run every tool on every project. Detect the language and framework first.


**Make it agentic: let Kode fix what it finds**

This is where I think you can differentiate Kontinue AI.

Imagine this workflow:

A developer clicks **Review Changes**.

Kode finds:

- 2 potential bugs.
- 1 security issue.
- 3 performance improvements.

The developer clicks an issue and sees:

**Fix with Kode**

Kode sends the finding and relevant source context to the coding agent.

The agent:

1. Understands the finding.
2. Inspects the surrounding implementation.
3. Generates a patch.
4. Shows the proposed diff.
5. Waits for approval.
6. Applies the change.
7. Runs relevant tests.
8. Re-runs the review.

The user can also select **Fix all high-severity issues**.

I would make this a controlled workflow. Don't silently modify files just because a review found something.


**Integrate it with Claude Code and Codex**

This is particularly interesting for Kontinue because Kode already supports different coding agents.

I wouldn't build the review feature around Claude Code or Codex specifically.

Instead, make it an independent service that can communicate with whichever coding agent the developer is using.

A developer uses Codex to implement a feature. Kode independently reviews the changes using Claude.

If Claude discovers a bug, the developer can click **Fix with Codex**.

Or the reverse: Claude writes the code, GPT reviews it, and Claude fixes the identified issues.

This gives you something quite interesting: **AI writes the code, another AI reviews it, and the original agent fixes it.**


**Review the AI agent's work automatically.**

Imagine someone enables: Review after agent finishes/after every commit/Automatically fix critical issues.


My recommendation is to use a strong reasoning model as your primary reviewer, rather than simply choosing the model that's best at generating code.

Code review is a different task from code generation. A model needs to be skeptical, understand dependencies, trace execution paths and distinguish actual bugs from hypothetical problems.


**Skills Kode Review should have**

**bug-detection**: Logic errors, race conditions, null handling, edge cases, regressions and incorrect assumptions.

**security-audit**: OWASP risks, authentication, authorization, injection, secrets, insecure APIs and data exposure.

**performance-analysis**: Memory leaks, unnecessary computation, N+1 queries, rendering problems, network overhead and inefficient algorithms.

**code-quality**: Maintainability, readability, duplication, complexity, SOLID principles and architectural consistency.

**test-coverage**: Missing tests, inadequate assertions, edge cases, integration tests and regression coverage.

**database-review**: Query efficiency, transactions, schema changes, indexes, data integrity and migration safety.

**architecture-review**: Separation of concerns, dependency boundaries, scalability and consistency with existing architecture.

Also add

- `api-design`: API contracts, backwards compatibility and error handling.
- `accessibility-review`: WCAG, keyboard navigation and screen readers.
- `concurrency-review`: Race conditions, deadlocks and synchronization.
- `dependency-audit`: Vulnerable, outdated or unnecessary dependencies.
- `documentation-review`: Incorrect or outdated documentation.

**What should each skill actually contain?**

This is important. Don't just create a Markdown file saying:

"You are an expert security engineer. Find security problems."

That doesn't make the model a better reviewer.

Each skill should contain four things:

1. **Expertise:** What the reviewer needs to understand.
2. **Checklist:** What to investigate.
3. **Methodology:** How to investigate it.
4. **Output rules:** What qualifies as a finding.

For example, your `security-audit` skill should have instructions like these:

```

---
name: security-audit
description: >
  Reviews code changes for exploitable security
  vulnerabilities, insecure data handling and
  authorization failures.
---

# Security Audit Skill

## Objective
Identify genuine security vulnerabilities introduced
by the proposed changes.

## Review checklist

### Authentication
- Are sessions validated correctly?
- Are tokens verified and expiration enforced?
- Can authentication be bypassed?

### Authorization
- Are permissions checked server-side?
- Can users access another user's resources?
- Are ownership checks enforced?

### Injection
- SQL injection
- Command injection
- XSS
- SSRF
- Path traversal

### Data protection
- Are secrets exposed?
- Is sensitive information logged?
- Is user data improperly transmitted?
- Are encryption requirements respected?

### API security
- Are inputs validated?
- Is rate limiting required?
- Are endpoints properly protected?

## Investigation methodology

1. Inspect the changed code.
2. Trace relevant execution paths.
3. Inspect authentication and authorization
   dependencies.
4. Check how untrusted input flows through the system.
5. Verify whether the vulnerability is exploitable.
6. Identify the exact affected lines.

## Finding requirements

Only report issues supported by evidence.

For each finding provide:
- Vulnerability
- Severity
- Affected file and line
- Exploitation scenario
- Evidence
- Recommended remediation

Do not report hypothetical vulnerabilities
without a credible attack path.
```

You should follow this structure for every skill, with domain-specific checklists and investigation techniques.

**Don't just load all the skills every time**

I'd build a skill-selection system.

For example, when a developer changes a React component:

- Load `bug-detection`.
- Load `performance-analysis`.
- Load `code-quality`.
- Load `accessibility-review` if relevant.

When they change an authentication endpoint:

- Load `security-audit`.
- Load `bug-detection`.
- Load `api-design`.
- Load `test-coverage`.

This prevents wasting tokens on irrelevant instructions.

You can make the skills discoverable through a registry:

```
kode-review/
├── SKILL.md
├── skills/
│   ├── bug-detection/
│   │   └── SKILL.md
│   ├── security-audit/
│   │   └── SKILL.md
│   ├── performance-analysis/
│   │   └── SKILL.md
│   ├── code-quality/
│   │   └── SKILL.md
│   ├── test-coverage/
│   │   └── SKILL.md
│   ├── database-review/
│   │   └── SKILL.md
│   └── architecture-review/
│       └── SKILL.md
```

The root `SKILL.md` acts as the review orchestrator. It determines which specialist skills to load based on the diff.

You can also make the skills language-aware. For example, a TypeScript project should get TypeScript-specific checks, while a Rust project gets Rust-specific checks.
