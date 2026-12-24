## Story & Spec Reference
- **Story ID:** `US-xx`
- **Spec / Plan:** <!-- Link to spec/plan in docs/superpowers/ -->

## What & Why
<!-- Summarize the change and the motivation behind it. -->

## Test Evidence
- **TDD (Red → Green):** <!-- Summarize the failing tests written first and the passing run after implementation. -->
- **CI / Local Checks:** <!-- Paste or summarize check results (`backend-check`, `frontend-check`, `openapi-drift`, `docker-build`). -->

## Migration / Rollback Note
<!-- Note any database migrations, config/env changes, or rollback steps (or write "N/A"). -->

## UI Screenshot (if applicable)
<!-- Attach before/after screenshots for UI changes, or remove/mark N/A. -->

## Checklist
- [ ] No `f64` / `f32` used for money
- [ ] No `.unwrap()` / `.expect()` on runtime code paths
- [ ] OpenAPI spec and frontend client regenerated if API changed
- [ ] Explicit user permission obtained before each commit; merged exclusively via GitHub PR (no local merges to `main`)
- [ ] Conventional Commit message and clean `git diff` self-review completed
