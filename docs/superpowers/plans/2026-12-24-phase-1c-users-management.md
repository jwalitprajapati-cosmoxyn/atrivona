# Phase 1C — Users Management Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver admin user management (`GET`, `POST`, `PATCH /api/v1/users`) backed by a transactional `UserService` that atomically writes `audit_logs` rows and revokes all refresh tokens on deactivation, plus the `UsersPage` admin UI.

**Architecture:** Adds `app::users` (`UserUnitOfWork`, `UserService` gated by `Authorizer`), `infra::repos::user_uow` (`PgUserUnitOfWork` executing user write + optional token revocation + `insert_audit_log_tx` in one `sqlx::Transaction`), Axum routes in `api`, and `UsersPage` mounted at `/admin` in `frontend`.

**Tech Stack:** Rust 1.100+ (`sqlx` 0.9, `axum`, `utoipa`, `argon2`, `thiserror`, `uuid`), React + TypeScript (`react-hook-form`, `zod`, `@hookform/resolvers`, `@tanstack/react-query`, `openapi-fetch`, Vitest, RTL, MSW), PostgreSQL 16.

**Spec:** `docs/superpowers/specs/2026-12-24-atrivona-admin-design.md` | **Rollup Index:** `docs/superpowers/plans/2026-12-24-phase-1-auth-audit-attachments.md` *(Prerequisite: Phase 1B merged to `main`)*

---

## Global Constraints

- **Prerequisite:** Execute only after Phase 1B is merged to `main`.
- Strict TDD (`Red → Green → Refactor`); never skip, weaken, or delete tests.
- Never commit directly to `main` and never merge into `main` locally; use short-lived feature branches with Conventional Commits. **Ask explicit user permission before every `git commit`** (show branch, changed files, proposed message). Push, open the PR, and squash-merge **exclusively on GitHub**; sync local `main` with `git switch main && git pull --ff-only origin main`.
- Zero `unwrap()` / `expect()` on runtime paths; uniform `ErrorEnvelope` responses.
- Every user mutation writes its `audit_logs` row **in the same PostgreSQL transaction**.
- Fine-grained RBAC stays deferred: `Authorizer` checks `Action::UsersRead` / `Action::UsersWrite`.
- OpenAPI drift forbidden: regenerate `docs/openapi.json` and `frontend/src/api/schema.d.ts`.

## Review Focus

1. **Orphan audit row on failed user mutation:** Inserting a duplicate email (even differing only in case) must roll back the transaction and return HTTP `409 CONFLICT` with zero orphan `audit_logs` rows. *(Pinned in Task 1, Step 3 & Step 4)*
2. **Deactivated user still holding active session:** Setting `is_active = false` must revoke all of the user's refresh tokens in the same transaction and immediately block both `GET /api/v1/auth/me` and `POST /api/v1/auth/refresh`. *(Pinned in Task 1, Step 3 & Step 4)*
3. **Self-validation & duplicate UI errors:** `UsersPage` must validate email, name, and minimum 8-character password via Zod before calling the API, and surface server `409 CONFLICT` errors inline in the modal. *(Pinned in Task 2, Step 2)*

---

## File Structure

| Path | Responsibility |
|---|---|
| `backend/crates/app/src/users.rs` | `CreateUserInput`, `UpdateUserInput`, `UserError`, `UserUnitOfWork`, `UserService` |
| `backend/crates/infra/src/repos/user_uow.rs` | `PgUserUnitOfWork` (single DB tx: user write + token revocation on deactivate + `insert_audit_log_tx`) |
| `backend/crates/infra/tests/audit_atomicity_test.rs` | `#[sqlx::test]` proving rollback atomicity and deactivation token revocation |
| `backend/crates/api/src/routes/users.rs` | `GET /api/v1/users`, `POST /api/v1/users`, `PATCH /api/v1/users/{id}` |
| `backend/crates/api/tests/users_api_test.rs` | API tests covering `401`, `403`, `409`, audit logging, and deactivation lockout |
| `docs/openapi.json`, `frontend/src/api/schema.d.ts` | Regenerated OpenAPI spec & TS types |
| `frontend/src/pages/UsersPage.tsx`, `UsersPage.test.tsx` | Users table, Create User modal, edit name/role, active/inactive toggle |
| `frontend/src/App.tsx` | Mount `UsersPage` at `/admin` |

---

### Task 1: Transactional `UserService`, `PgUserUnitOfWork` & `/api/v1/users` Endpoints

**Branch:** `feat/phase-1c-users-api`

**Files:**
- Modify: `backend/crates/app/src/lib.rs`
- Create: `backend/crates/app/src/users.rs`
- Modify: `backend/crates/infra/src/repos/mod.rs`
- Create: `backend/crates/infra/src/repos/user_uow.rs`
- Test: `backend/crates/infra/tests/audit_atomicity_test.rs`
- Modify: `backend/crates/api/src/{routes/mod.rs,openapi.rs,main.rs}`
- Create: `backend/crates/api/src/routes/users.rs`
- Test: `backend/crates/api/tests/users_api_test.rs`
- Regenerate: `docs/openapi.json`

**Interfaces:**
- Consumes: `domain::{auth, audit}`, `app::auth::{UserProfile, PasswordHasher}` (Phase 1A), `app::authorizer::{Authorizer, Action}` & `infra::repos::audit_repo::insert_audit_log_tx` (Phase 1B)
- Produces:
  - `app::users::{CreateUserInput, UpdateUserInput, UserError, UserUnitOfWork, UserService}`
    - `UserService::list(&self, actor: &Actor) -> Result<Vec<UserProfile>, UserError>`
    - `UserService::create(&self, actor: &Actor, input: CreateUserInput) -> Result<UserProfile, UserError>`
    - `UserService::update(&self, actor: &Actor, id: UserId, input: UpdateUserInput) -> Result<UserProfile, UserError>`
  - Endpoints: `GET /api/v1/users`, `POST /api/v1/users`, `PATCH /api/v1/users/{id}` (`200`/`201`, `401`, `403`, `404`, `409`, `422`)

- [ ] **Step 1: Create branch and write failing `UserService` unit tests**

Run: `git switch -c feat/phase-1c-users-api`
Test: `user_service_propagates_authorizer_forbidden_without_touching_uow`; `user_service_validates_non_empty_name_email_and_password_min_length_8`.
Run: `cargo test --manifest-path backend/Cargo.toml -p app`
Expected: FAIL.

- [ ] **Step 2: Implement `app::users` and verify pass**

Run: `cargo test --manifest-path backend/Cargo.toml -p app`
Expected: PASS.

- [ ] **Step 3: Write failing `audit_atomicity_test.rs` (pins Review Focus #1 & #2)**

Assert:
- `create_user_writes_user_and_audit_log_in_same_tx` (`module="users"`, `action="user_created"`)
- `duplicate_email_case_insensitive_rolls_back_without_orphan_audit_log`
- `deactivating_user_revokes_all_refresh_tokens_atomically`

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test audit_atomicity_test`
Expected: FAIL.

- [ ] **Step 4: Implement `PgUserUnitOfWork`, write failing `users_api_test.rs`, implement `routes/users.rs`**

`users_api_test.rs` asserts:
- `unauthenticated_users_returns_401`
- `create_and_update_user_emits_audit_log_entries`
- `duplicate_email_returns_409_conflict`
- `deactivated_user_cannot_call_me_or_refresh`
- `denying_authorizer_returns_403_json_error_envelope`

Inside `PgUserUnitOfWork`, open one `sqlx::Transaction`, perform user write + optional `UPDATE refresh_tokens SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL` + `insert_audit_log_tx`, and commit. Register endpoints in `openapi.rs`.

Run:
```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo fmt --manifest-path backend/Cargo.toml --all -- --check
cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path backend/Cargo.toml --workspace
cargo run --manifest-path backend/Cargo.toml --bin export-openapi -- docs/openapi.json
```
Expected: All exit `0`.

- [ ] **Step 5: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/ docs/openapi.json
git commit -m "feat(users): add transactional UserService and /api/v1/users endpoints"
git push -u origin feat/phase-1c-users-api
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.

---

### Task 2: Frontend `UsersPage` Admin UI

**Branch:** `feat/phase-1c-users-ui`

**Files:**
- Regenerate: `frontend/src/api/schema.d.ts`
- Create: `frontend/src/pages/UsersPage.tsx`
- Test: `frontend/src/pages/UsersPage.test.tsx`
- Modify: `frontend/src/App.tsx`

**Interfaces:**
- Consumes: `docs/openapi.json` (Task 1)
- Produces: `UsersPage` routed at `/admin` (table, Create User modal, edit name/role modal, active/inactive toggle)

- [ ] **Step 1: Regenerate TypeScript schema**

Run: `npm --prefix frontend run api:gen`
Expected: `frontend/src/api/schema.d.ts` includes `/api/v1/users` and `/api/v1/users/{id}`.

- [ ] **Step 2: Write failing `frontend/src/pages/UsersPage.test.tsx` (pins Review Focus #3)**

Using MSW:
- `renders_users_list_with_role_and_status_badges`
- `validates_create_user_form_with_zod_before_submit`
- `creates_user_and_refreshes_table`
- `shows_inline_error_on_409_duplicate_email`
- `toggles_user_active_status_via_patch`

Run: `npm --prefix frontend run test -- --run`
Expected: FAIL.

- [ ] **Step 3: Implement `UsersPage.tsx` and wire `/admin` route in `App.tsx`**

Match `tokens.css` variables and accessible labels (`<label htmlFor>`, `aria-label`).

- [ ] **Step 4: Run full local CI parity verification**

Run: `powershell -ExecutionPolicy Bypass -File scripts/verify-ci-local.ps1`
Expected: exits `0`.

- [ ] **Step 5: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- frontend/
git commit -m "feat(frontend): add UsersPage admin management UI"
git push -u origin feat/phase-1c-users-ui
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.
