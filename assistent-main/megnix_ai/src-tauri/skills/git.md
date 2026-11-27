---
name: git
description: Version control operations — clone, commit, branch, merge, push, pull, and history
---

# Git Skill

Use when the user needs repository operations: status, commits, branches, remotes, history, or collaboration workflows.

## Before You Start

1. Confirm git is available: `git --version` via `execute_power_shell`.
2. If missing, load the `winget` skill: `winget install Git.Git`.
3. `cd` to the repository root before running git commands — verify with `git rev-parse --show-toplevel`.
4. Never run destructive commands (`reset --hard`, `push --force`, `clean -fd`) without explicit user confirmation.

## Workflow

1. **Locate repo** — find `.git` or run `git status` in the working directory.
2. **Inspect** — `git status`, `git log --oneline -10`, `git branch -a` as needed.
3. **Act** — stage, commit, branch, merge, pull, push per user intent.
4. **Verify** — re-run `git status` and relevant log/diff commands.
5. **Report** — branch, commit hash, files changed, push/pull outcome.

## Common Commands

| Task | Command |
|------|---------|
| Status | `git status` |
| Short log | `git log --oneline -15` |
| Diff unstaged | `git diff` |
| Diff staged | `git diff --staged` |
| Stage all | `git add -A` |
| Stage file | `git add path/to/file` |
| Commit | `git commit -m "message"` |
| New branch | `git checkout -b feature/name` |
| Switch branch | `git checkout main` |
| Pull | `git pull` |
| Push | `git push` |
| Clone | `git clone <url>` |
| Remote list | `git remote -v` |
| Stash | `git stash push -m "wip"` |
| Stash pop | `git stash pop` |

## Commit Message Standards

- Imperative mood: "Add feature" not "Added feature"
- First line ≤ 72 characters
- Body explains why, not just what
- Reference issue ids when user provides them

## Branching

- `main` / `master` — production-ready code
- `feature/*` — new work
- `fix/*` — bug fixes
- Never force-push to shared main/master without explicit user request

## Safety Rules

- **Never** `git push --force` to main/master unless user explicitly requests it.
- **Never** `git reset --hard` without warning about data loss.
- **Never** commit secrets (.env, keys, credentials) — check `git diff` before commit.
- If merge conflicts occur, report conflicted files and pause for user direction unless asked to resolve.

## Authentication

- HTTPS remotes may prompt for credentials — report if auth fails; do not embed tokens in commands.
- SSH remotes require configured keys — if `Permission denied (publickey)`, tell user to check SSH setup.

## Errors

- `not a git repository` — cd to correct folder or run `git init` / `git clone`
- `failed to push` — may need `git pull --rebase` first; explain divergence
- `merge conflict` — list files, show conflict markers guidance, do not auto-resolve blindly
