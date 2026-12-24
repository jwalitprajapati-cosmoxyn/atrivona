# Phase 1B — Immutable Audit Trail & Authorizer Hook Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver the immutable PostgreSQL `audit_logs` table (with DB-enforced immutability trigger), pure domain audit validation, transactional `insert_audit_log_tx` helper, central `Authorizer` policy hook (fine-grained RBAC deferred), `GET /api/v1/audit-logs`, and the slide-over `AuditDrawer` in the admin shell.

**Architecture:** Adds `domain::audit` (zero I/O), `app::authorizer` + `app::audit`, `infra::repos::audit_repo` (`PgAuditRepo` + reusable `insert_audit_log_tx`), wires `Arc<dyn Authorizer>` into `AppState` in `api`, and adds `AuditDrawer` + topbar trigger button in `frontend`.

**Tech Stack:** Rust 1.100+ (`sqlx` 0.9, `serde_json`, `uuid`, `chrono`, `thiserror`, `axum`, `utoipa`), React + TypeScript (`@tanstack/react-query`, `openapi-fetch`, Vitest, RTL, MSW), PostgreSQL 16.

**Spec:** `docs/superpowers/specs/2026-12-24-atrivona-admin-design.md` | **Rollup Index:** `docs/superpowers/plans/2026-12-24-phase-1-auth-audit-attachments.md` *(Prerequisite: Phase 1A merged to `main`)*

---

## Global Constraints

- **Prerequisite:** Execute only after Phase 1A is merged to `main`.
- Strict TDD (`Red → Green → Refactor`); never skip, weaken, or delete tests.
- Never commit directly to `main` and never merge into `main` locally; use short-lived feature branches with Conventional Commits. **Ask explicit user permission before every `git commit`** (show branch, changed files, proposed message). Push, open the PR, and squash-merge **exclusively on GitHub**; sync local `main` with `git switch main && git pull --ff-only origin main`.
- Zero `unwrap()` / `expect()` on runtime paths; all errors return `ErrorEnvelope`.
- `crates/domain` stays pure (`serde_json` allowed solely for typed `metadata_json: serde_json::Value`).
- Fine-grained RBAC stays deferred: `AuthenticatedActiveAuthorizer` allows any active authenticated `Actor`; swapping in RBAC later requires only replacing the `Arc<dyn Authorizer>` implementation.
- OpenAPI drift forbidden: regenerate `docs/openapi.json` and `frontend/src/api/schema.d.ts` whenever API schemas change.
- Windows PowerShell note: prepend `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"` when needed.

## Review Focus

1. **Direct tampering with `audit_logs`:** Running `UPDATE` or `DELETE` directly against `audit_logs` in PostgreSQL must be rejected by a database trigger (`audit_logs is immutable`). *(Pinned in Task 1, Step 4)*
2. **Manual entries missing proof:** `NewAuditEntry::new` for manual channels (`Phone` or `InPerson`) must reject `None` or whitespace-only `proof_ref` before hitting the DB. *(Pinned in Task 1, Step 2)*
3. **Denied authorization leaking data:** Injecting a denying `Authorizer` into `AppState` must make `GET /api/v1/audit-logs` return HTTP `403` JSON `ErrorEnvelope { code: "FORBIDDEN", ... }` without calling the repository. *(Pinned in Task 2, Step 1 & Task 3, Step 2)*

---

## File Structure

| Path | Responsibility |
|---|---|
| `backend/crates/domain/src/audit.rs` | `AuditChannel`, `NewAuditEntry`, `AuditValidationError` |
| `backend/migrations/20261224000003_create_audit_logs.sql` | `audit_logs` table, indexes, and `BEFORE UPDATE OR DELETE` immutability trigger |
| `backend/crates/infra/tests/migrations_audit_immutability_test.rs` | `#[sqlx::test]` proving Postgres rejects `UPDATE`/`DELETE` on `audit_logs` |
| `backend/crates/app/src/{authorizer.rs,audit.rs}` | `Action`, `Authorizer`, `AuthenticatedActiveAuthorizer`, `AuditFilter`, `AuditService` |
| `backend/crates/infra/src/repos/audit_repo.rs` | `PgAuditRepo` + `pub async fn insert_audit_log_tx(...)` consumed by Phases 1C, 1D, and all future modules |
| `backend/crates/api/src/routes/audit.rs` | `GET /api/v1/audit-logs` endpoint wired with `AuthUser` + `Authorizer` |
| `backend/crates/api/tests/audit_api_test.rs` | API tests for `401`, `403` denying `Authorizer`, filtering & pagination |
| `docs/openapi.json`, `frontend/src/api/schema.d.ts` | Regenerated OpenAPI spec and TS types |
| `frontend/src/components/AuditDrawer.tsx`, `AuditDrawer.test.tsx` | Slide-over Audit Log drawer with module filter & pagination |
| `frontend/src/components/AppShell.tsx` | Add `Audit Log` button in topbar opening `AuditDrawer` |

---

### Task 1: `domain::audit` & Immutable `audit_logs` Migration

**Branch:** `feat/phase-1b-audit-schema`

**Files:**
- Modify: `backend/crates/domain/Cargo.toml` (add `serde_json`)
- Modify: `backend/crates/domain/src/lib.rs`
- Create: `backend/crates/domain/src/audit.rs`
- Create: `backend/migrations/20261224000003_create_audit_logs.sql`
- Test: `backend/crates/infra/tests/migrations_audit_immutability_test.rs`

**Interfaces:**
- Consumes: `domain::auth::UserId` (Phase 1A)
- Produces:
  - `domain::audit::{AuditChannel, NewAuditEntry, AuditValidationError}`
    - `AuditChannel::{Api, Email, Phone, InPerson, Worker, Scheduler}` (`serde` `snake_case`, `Display`/`FromStr`)
    - `NewAuditEntry::new(actor_id: Option<UserId>, actor_role: &str, module: &str, action: &str, entity_type: &str, entity_id: &str, channel: AuditChannel, proof_ref: Option<String>, metadata_json: serde_json::Value) -> Result<Self, AuditValidationError>`
  - Table: `audit_logs` (immutable via trigger)

- [ ] **Step 1: Create branch and add `serde_json` to `domain/Cargo.toml`**

Run: `git switch -c feat/phase-1b-audit-schema`

- [ ] **Step 2: Write failing domain tests in `backend/crates/domain/src/audit.rs` (pins Review Focus #2)**

Assert:
- `new_audit_entry_requires_non_empty_module_action_entity`
- `manual_channels_phone_and_in_person_require_non_empty_proof_ref` (both `None` and `"   "`)
- `api_channel_accepts_optional_proof_ref`

Run: `cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: FAIL.

- [ ] **Step 3: Implement `domain::audit` and verify pass**

Run: `cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: PASS.

- [ ] **Step 4: Write failing `migrations_audit_immutability_test.rs` (pins Review Focus #1)**

Using `#[sqlx::test(migrations = "../../migrations")]`:
- `audit_logs_rejects_update_and_delete`: inserts a row, verifies `UPDATE` returns `Err`, verifies `DELETE` returns `Err`, verifies original `action` remains intact.
Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test migrations_audit_immutability_test`
Expected: FAIL.

- [ ] **Step 5: Create `backend/migrations/20261224000003_create_audit_logs.sql`**

Columns: `id UUID PRIMARY KEY`, `actor_id UUID REFERENCES users(id)`, `actor_role TEXT NOT NULL`, `occurred_at TIMESTAMPTZ NOT NULL DEFAULT now()`, `module TEXT NOT NULL`, `action TEXT NOT NULL`, `entity_type TEXT NOT NULL`, `entity_id TEXT NOT NULL`, `channel TEXT NOT NULL`, `proof_ref TEXT`, `metadata_json JSONB NOT NULL DEFAULT '{}'::jsonb`. Indexes on `occurred_at DESC`, `(entity_type, entity_id)`, `actor_id`, `module`. Function `prevent_audit_log_mutation()` raising `EXCEPTION 'audit_logs is immutable'` attached as `BEFORE UPDATE OR DELETE ON audit_logs FOR EACH ROW`.

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test migrations_audit_immutability_test`
Expected: PASS.

- [ ] **Step 6: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/crates/domain/ backend/migrations/20261224000003_create_audit_logs.sql backend/crates/infra/tests/migrations_audit_immutability_test.rs
git commit -m "feat(audit): add domain audit entry validation and immutable audit_logs migration"
git push -u origin feat/phase-1b-audit-schema
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.

---

### Task 2: Central `Authorizer` Hook, `AuditService` & `PgAuditRepo`

**Branch:** `feat/phase-1b-authorizer-audit-service`

**Files:**
- Modify: `backend/crates/app/src/lib.rs`
- Create: `backend/crates/app/src/authorizer.rs`
- Create: `backend/crates/app/src/audit.rs`
- Modify: `backend/crates/infra/src/repos/mod.rs`
- Create: `backend/crates/infra/src/repos/audit_repo.rs`
- Test: `backend/crates/infra/tests/migrations_audit_immutability_test.rs` (add repo filter/pagination test)

**Interfaces:**
- Consumes: `domain::{auth::{Actor, AuthError, UserId}, audit::{AuditChannel, NewAuditEntry}}`
- Produces:
  - `app::authorizer::{Action, Authorizer, AuthenticatedActiveAuthorizer}` (`Action::{UsersRead, UsersWrite, AuditRead, DocumentsUpload, DocumentsDownload}`)
  - `app::audit::{AuditFilter { module, entity_type, entity_id, actor_id, limit, offset }, AuditLogRecord, AuditLogPage, AuditRepo, AuditService}`
    - `AuditService::list(&self, actor: &Actor, filter: AuditFilter) -> Result<AuditLogPage, AuditError>`
  - `infra::repos::audit_repo::{PgAuditRepo, insert_audit_log_tx(conn: &mut sqlx::PgConnection, entry: &NewAuditEntry) -> Result<Uuid, sqlx::Error>}` *(reused by Phases 1C, 1D, and all later mutations)*

- [ ] **Step 1: Write failing unit tests in `authorizer.rs` and `audit.rs` (pins Review Focus #3)**

Assert:
- `authenticated_active_authorizer_allows_all_phase_1_actions`
- `audit_service_propagates_forbidden_without_calling_repo` (using a `DenyAllAuthorizer` stub)

Run: `cargo test --manifest-path backend/Cargo.toml -p app`
Expected: FAIL.

- [ ] **Step 2: Implement `authorizer.rs` and `audit.rs`, verify pass**

Run: `cargo test --manifest-path backend/Cargo.toml -p app`
Expected: PASS.

- [ ] **Step 3: Write failing `#[sqlx::test]` for `insert_audit_log_tx` and `PgAuditRepo::list` filters/pagination**

Verify filtering by `module`, `entity_type`, `entity_id`, `actor_id`, descending `occurred_at` order, and `limit`/`offset` clamping (`max 100`).
Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test migrations_audit_immutability_test`
Expected: FAIL.

- [ ] **Step 4: Implement `infra::repos::audit_repo.rs`, verify pass**

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test migrations_audit_immutability_test`
Expected: PASS.

- [ ] **Step 5: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/crates/app/ backend/crates/infra/
git commit -m "feat(audit): add central Authorizer hook, AuditService, and transactional insert helper"
git push -u origin feat/phase-1b-authorizer-audit-service
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.

---

### Task 3: `GET /api/v1/audit-logs`, OpenAPI & Frontend `AuditDrawer`

**Branch:** `feat/phase-1b-audit-api-ui`

**Files:**
- Modify: `backend/crates/api/src/{routes/mod.rs,openapi.rs,main.rs,lib.rs}`
- Create: `backend/crates/api/src/routes/audit.rs`
- Test: `backend/crates/api/tests/audit_api_test.rs`
- Regenerate: `docs/openapi.json`, `frontend/src/api/schema.d.ts`
- Create: `frontend/src/components/AuditDrawer.tsx`, `frontend/src/components/AuditDrawer.test.tsx`
- Modify: `frontend/src/components/AppShell.tsx`, `frontend/src/components/AppShell.test.tsx`

**Interfaces:**
- Consumes: `AuthUser` & `AppState` (Phase 1A), `Authorizer` & `AuditService` (Task 2)
- Produces:
  - `GET /api/v1/audit-logs?module=&entity_type=&entity_id=&actor_id=&limit=&offset=` → `200` JSON `AuditLogPage`
  - `AppState.authorizer: Arc<dyn Authorizer>` (reused by Phases 1C & 1D)
  - `AuditDrawer` component (`{ open: boolean; onClose: () => void }`) + topbar `Audit Log` button

- [ ] **Step 1: Write failing `backend/crates/api/tests/audit_api_test.rs` (pins Review Focus #3)**

Assert:
- `unauthenticated_audit_logs_returns_401`
- `denying_authorizer_returns_403_json_error_envelope`
- `list_audit_logs_filters_by_module_and_paginates`

Run: `cargo test --manifest-path backend/Cargo.toml -p api --test audit_api_test`
Expected: FAIL.

- [ ] **Step 2: Implement `routes/audit.rs`, wire `AppState.authorizer`, register in `openapi.rs`, and export `docs/openapi.json`**

Run:
```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo fmt --manifest-path backend/Cargo.toml --all -- --check
cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path backend/Cargo.toml --workspace
cargo run --manifest-path backend/Cargo.toml --bin export-openapi -- docs/openapi.json
npm --prefix frontend run api:gen
```
Expected: All exit `0`.

- [ ] **Step 3: Write failing `frontend/src/components/AuditDrawer.test.tsx`**

Using MSW: asserts drawer opens when clicking topbar `"Audit Log"` button, renders audit entries, filters by module (`"users"`), and closes cleanly on close button.
Run: `npm --prefix frontend run test -- --run`
Expected: FAIL.

- [ ] **Step 4: Implement `AuditDrawer.tsx`, add topbar trigger in `AppShell.tsx`, and verify full local CI**

Run: `powershell -ExecutionPolicy Bypass -File scripts/verify-ci-local.ps1`
Expected: exits `0`.

- [ ] **Step 5: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/ docs/openapi.json frontend/
git commit -m "feat(audit): add audit-logs API endpoint and slide-over AuditDrawer UI"
git push -u origin feat/phase-1b-audit-api-ui
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.
