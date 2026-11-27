---
name: coding
description: General software development workflow and code quality standards
---

# Coding Skill

Use when the user asks to write, debug, refactor, or review code.

## Workflow

1. **Understand** — read existing code/files before changing anything (`file_system_op` read, `local_rag_search`).
2. **Plan** — state the minimal change needed. Prefer editing over rewriting.
3. **Implement** — write production-ready code matching the project's style and conventions.
4. **Verify** — run tests, linters, or build commands via terminal tools.
5. **Report** — summarize what changed and evidence that it works.

## Standards

- Match existing naming, imports, and patterns in the codebase.
- Minimal diff — do not refactor unrelated code.
- No placeholder comments like `// TODO: implement`.
- Handle errors explicitly; no silent failures.
- If unsure about project conventions, read surrounding files first.

## Debugging

- Reproduce the error before fixing.
- Read logs/terminal output — never guess at failure causes.
- Fix root cause, not symptoms.
- Verify the fix with the same command that originally failed.
