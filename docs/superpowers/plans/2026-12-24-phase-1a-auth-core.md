# Phase 1A — Auth Core & Login Flow Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver session authentication end-to-end: `users` and `refresh_tokens` schema, Argon2id password hashing, HS256 JWT access tokens with rotating refresh cookies and token-reuse family revocation, per-IP login rate limiting, local-only `seed-admin` CLI, and the React `LoginPage`, `AuthContext`, `ProtectedRoute`, single-flight `401` refresh interceptor, and Logout flow.

**Architecture:** Extends the Phase 0 five-crate workspace with pure auth types in `domain`, auth service/traits in `app`, Argon2id/JWT/SQLx repos in `infra`, cookie/Bearer auth extractor + rate-limited `/api/v1/auth/*` endpoints in `api`, and React auth state/login screens backed by the regenerated OpenAPI client in `frontend`.

**Tech Stack:** Rust 1.100+ (`axum`, `axum-extra` cookies, `argon2`, `jsonwebtoken`, `sha2`, `hex`, `rand`, `sqlx` 0.9, `utoipa`, `thiserror`, `uuid`, `chrono`), React + TypeScript + Vite (`react-hook-form`, `zod`, `@hookform/resolvers`, `@tanstack/react-query`, `react-router-dom`, `openapi-fetch`, Vitest, RTL, MSW), PostgreSQL 16.

**Spec:** `docs/superpowers/specs/2026-12-24-atrivona-admin-design.md` | **Rollup Index:** `docs/superpowers/plans/2026-12-24-phase-1-auth-audit-attachments.md` *(Prerequisite: Phase 0 merged to `main`)*

---

## Global Constraints

- **Prerequisite:** Execute only after Phase 0 is merged to `main` (Docker Desktop running with `postgres` and `redis` healthy).
- Strict TDD (`Red → Green → Refactor`) on every behavior; never skip, weaken, or delete tests.
- Never commit directly to `main` and never merge into `main` locally; use short-lived feature branches with Conventional Commits (`feat(...)`, `test(...)`, `chore(...)`). **Ask explicit user permission before every `git commit`** (show branch, changed files, proposed message). Push, open the PR, and squash-merge **exclusively on GitHub**; sync local `main` with `git switch main && git pull --ff-only origin main`.
- Zero `unwrap()` / `expect()` on runtime paths; all errors return `ErrorEnvelope { code, message, field_errors?, request_id }`.
- `crates/domain` stays pure (zero I/O, zero SQLx/Axum/Redis/Argon2/filesystem dependencies).
- OpenAPI drift forbidden: regenerate `docs/openapi.json` and `frontend/src/api/schema.d.ts` whenever API schemas change; run `cargo sqlx prepare --workspace` if compile-time `sqlx::query!` macros are used.
- Windows PowerShell note: prepend `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"` when `%USERPROFILE%\.cargo\bin` is not inherited.

## Review Focus

1. **Stolen refresh token replay (token reuse):** Presenting an already-rotated or revoked refresh token must revoke the entire `family_id` and return HTTP `401` (`TOKEN_REUSED`) so both attacker and victim sessions are invalidated immediately. *(Pinned in Task 2, Step 1 & Task 3, Step 2)*
2. **Login brute-force attempts:** Exceeding `LOGIN_RATE_LIMIT_PER_MIN` from one IP must return HTTP `429` (`RATE_LIMITED`) with a JSON `ErrorEnvelope` instead of hitting Argon2id endlessly. *(Pinned in Task 3, Step 2)*
3. **Frontend infinite `401` refresh loop:** When `POST /api/v1/auth/refresh` returns `401`, `apiClient` must stop retrying immediately, clear auth state, and redirect to `/login`. *(Pinned in Task 3, Step 5)*

---

## File Structure

| Path | Responsibility |
|---|---|
| `backend/crates/domain/src/auth.rs` | `UserId`, `Role::Admin`, `Actor`, `AuthError` |
| `backend/migrations/20261224000002_create_users_and_refresh_tokens.sql` | `users` and `refresh_tokens` tables (`family_id`, unique `token_hash`, case-insensitive email index) |
| `backend/crates/app/src/auth.rs` | Auth traits (`PasswordHasher`, `TokenIssuer`, `UserRepo`, `RefreshTokenRepo`) & `AuthService` |
| `backend/crates/infra/src/security.rs` | `Argon2PasswordHasher`, `JwtTokenIssuer`, `generate_refresh_token`, `hash_refresh_token` |
| `backend/crates/infra/src/repos/{mod.rs,user_repo.rs,refresh_token_repo.rs}` | SQLx repositories for users and refresh tokens |
| `backend/crates/infra/tests/auth_repo_test.rs` | Postgres constraint & token-rotation integration tests (`#[sqlx::test]`) |
| `backend/crates/api/src/bin/seed_admin.rs` | Local-only idempotent bootstrap `admin` user CLI |
| `backend/crates/api/src/{config.rs,error.rs,openapi.rs,main.rs}` | Auth env config, error status mapping, OpenAPI registration |
| `backend/crates/api/src/middleware/{mod.rs,auth.rs,rate_limit.rs}` | Dual Bearer/cookie `AuthUser` extractor + per-IP sliding-window rate limiter |
| `backend/crates/api/src/routes/{mod.rs,auth.rs}` | `/api/v1/auth/{login,refresh,logout,me}` routes (keeping Phase 0 `build_router` intact) |
| `backend/crates/api/tests/auth_api_test.rs` | Full auth REST API integration tests |
| `.env.example`, `docker-compose.yml` | Auth env vars (`JWT_SECRET`, TTLs, `COOKIE_SECURE`, `LOGIN_RATE_LIMIT_PER_MIN`) |
| `docs/openapi.json`, `frontend/src/api/schema.d.ts` | Regenerated OpenAPI schema & TypeScript types |
| `frontend/src/api/client.ts` | `credentials: 'include'` + single-flight `401` refresh interceptor + auth helpers |
| `frontend/src/auth/{AuthContext.tsx,ProtectedRoute.tsx}` | Session restore, login/logout state, auth-gated route redirect |
| `frontend/src/pages/LoginPage.tsx`, `frontend/src/components/AppShell.tsx` | Login screen (`react-hook-form` + `zod`) + topbar user badge & Logout button |
| `frontend/src/auth/AuthRefresh.test.tsx`, `frontend/src/pages/LoginPage.test.tsx` | MSW tests covering single-flight refresh, non-looping logout, and login validation |

---

### Task 1: Domain Auth Types & `users` / `refresh_tokens` Migration

**Branch:** `feat/phase-1a-auth-schema`

**Files:**
- Modify: `backend/crates/domain/Cargo.toml` (add `uuid` with `v4`/`serde`, `chrono` with `serde`, `thiserror`)
- Modify: `backend/crates/domain/src/lib.rs`
- Create: `backend/crates/domain/src/auth.rs`
- Create: `backend/migrations/20261224000002_create_users_and_refresh_tokens.sql`
- Test: `backend/crates/infra/tests/auth_repo_test.rs` (initial migration test; expanded in Task 2)

**Interfaces:**
- Consumes: Phase 0 `domain` crate layout
- Produces:
  - `domain::auth::{UserId(pub Uuid), Role, Actor, AuthError}`
    - `Role::Admin` (`serde` `snake_case`, `Display`/`FromStr`, `ToSchema`, extensible for future RBAC)
    - `Actor { pub user_id: UserId, pub email: String, pub role: Role }`
    - `AuthError::{InvalidCredentials, InactiveUser, TokenExpired, TokenInvalid, TokenReused, Forbidden, RateLimited}`
  - Tables: `users`, `refresh_tokens`

- [ ] **Step 1: Create branch and add pure domain deps**

Run: `git switch -c feat/phase-1a-auth-schema`
Add `uuid` (`v4`, `serde`), `chrono` (`serde`), and `thiserror` to `backend/crates/domain/Cargo.toml`.

- [ ] **Step 2: Write failing domain unit tests in `backend/crates/domain/src/auth.rs`**

Assert `Role::Admin` serializes to `"admin"`, parses case-insensitively via `FromStr`, rejects unknown roles, and `UserId` round-trips through `serde_json`.
Run: `cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: FAIL.

- [ ] **Step 3: Implement `domain::auth` and re-export in `domain/src/lib.rs`**

Run: `cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: PASS.

- [ ] **Step 4: Write failing Postgres unique-email migration test in `backend/crates/infra/tests/auth_repo_test.rs`**

Using `#[sqlx::test(migrations = "../../migrations")]`:
- `users_email_unique_case_insensitive`: inserts `Admin@Atrivona.Local` and asserts inserting `admin@atrivona.local` returns a database error.
Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test auth_repo_test`
Expected: FAIL (table `users` does not exist).

- [ ] **Step 5: Create `backend/migrations/20261224000002_create_users_and_refresh_tokens.sql`**

- `users`: `id UUID PRIMARY KEY`, `email TEXT NOT NULL`, `name TEXT NOT NULL`, `password_hash TEXT NOT NULL`, `role TEXT NOT NULL DEFAULT 'admin'`, `is_active BOOLEAN NOT NULL DEFAULT TRUE`, `created_at TIMESTAMPTZ NOT NULL DEFAULT now()`, `updated_at TIMESTAMPTZ NOT NULL DEFAULT now()`, plus `CREATE UNIQUE INDEX users_email_lower_idx ON users (lower(email));`.
- `refresh_tokens`: `id UUID PRIMARY KEY`, `user_id UUID NOT NULL REFERENCES users(id)`, `family_id UUID NOT NULL`, `token_hash CHAR(64) NOT NULL UNIQUE`, `expires_at TIMESTAMPTZ NOT NULL`, `revoked_at TIMESTAMPTZ`, `replaced_by_id UUID REFERENCES refresh_tokens(id)`, `created_at TIMESTAMPTZ NOT NULL DEFAULT now()`, plus indexes on `user_id` and `family_id`.

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test auth_repo_test`
Expected: PASS.

- [ ] **Step 6: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/crates/domain/ backend/migrations/20261224000002_create_users_and_refresh_tokens.sql backend/crates/infra/tests/auth_repo_test.rs
git commit -m "feat(auth): add domain auth types and users/refresh_tokens migration"
git push -u origin feat/phase-1a-auth-schema
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.

---

### Task 2: AuthService, Argon2id, JWT/Rotating Refresh Tokens & `seed-admin` CLI

**Branch:** `feat/phase-1a-auth-service`

**Files:**
- Modify: `backend/Cargo.toml` (workspace deps: `argon2`, `jsonwebtoken`, `sha2`, `hex`, `rand`, `chrono`, `uuid`)
- Modify: `backend/crates/app/src/lib.rs`
- Create: `backend/crates/app/src/auth.rs`
- Modify: `backend/crates/infra/src/lib.rs`
- Create: `backend/crates/infra/src/security.rs`
- Create: `backend/crates/infra/src/repos/{mod.rs,user_repo.rs,refresh_token_repo.rs}`
- Modify: `backend/crates/infra/tests/auth_repo_test.rs`
- Create: `backend/crates/api/src/bin/seed_admin.rs`

**Interfaces:**
- Consumes: `domain::auth::{UserId, Role, Actor, AuthError}` (Task 1)
- Produces:
  - `app::auth::{UserRecord, UserProfile, AuthTokens, RefreshTokenRecord, PasswordHasher, TokenIssuer, UserRepo, RefreshTokenRepo, AuthService}`
    - `AuthService::login(&self, email: &str, password: &str) -> Result<(UserProfile, AuthTokens), AuthError>`
    - `AuthService::refresh(&self, raw_refresh_token: &str) -> Result<(UserProfile, AuthTokens), AuthError>`
    - `AuthService::logout(&self, raw_refresh_token: &str) -> Result<(), AuthError>`
    - `AuthService::me(&self, user_id: UserId) -> Result<UserProfile, AuthError>`
  - `infra::security::{Argon2PasswordHasher, JwtTokenIssuer, generate_refresh_token() -> String, hash_refresh_token(raw: &str) -> String}`
  - `infra::repos::{PgUserRepo, PgRefreshTokenRepo}` (including `revoke_all_for_user(user_id)` reused by Phase 1C)
  - Binary `seed-admin` (reads `APP_ENV`, `DATABASE_URL`, `SEED_ADMIN_EMAIL`, `SEED_ADMIN_PASSWORD`, `SEED_ADMIN_NAME`; refuses unless `APP_ENV == "local"`; idempotent on `lower(email)`)

- [ ] **Step 1: Write failing unit tests in `backend/crates/app/src/auth.rs` (pins Review Focus #1)**

Using in-memory fake repos/hasher/issuer:
- `login_succeeds_for_active_user_and_lowercases_email`
- `login_rejects_wrong_password_with_invalid_credentials`
- `login_rejects_inactive_user_with_inactive_user`
- `refresh_rotates_token_in_same_family_and_marks_old_revoked`
- `reusing_revoked_refresh_token_revokes_entire_family_and_returns_token_reused`
- `refresh_rejects_expired_token_with_token_expired`
- `logout_revokes_presented_token_idempotently`

Run: `cargo test --manifest-path backend/Cargo.toml -p app`
Expected: FAIL.

- [ ] **Step 2: Implement `app::auth` and verify pass**

Run: `cargo test --manifest-path backend/Cargo.toml -p app`
Expected: PASS.

- [ ] **Step 3: Write failing tests for `infra::security` and `PgUserRepo` / `PgRefreshTokenRepo`**

Assert:
- `argon2_hash_verifies_correct_password_and_rejects_wrong`
- `jwt_roundtrip_preserves_claims_and_rejects_expired_or_tampered_secret`
- `pg_refresh_token_rotate_atomically_revokes_old_and_inserts_new`
- `pg_refresh_token_revoke_family_marks_all_tokens_in_family_revoked`
- `pg_refresh_token_revoke_all_for_user_revokes_every_family`

Run: `cargo test --manifest-path backend/Cargo.toml -p infra`
Expected: FAIL.

- [ ] **Step 4: Implement `infra::security`, `PgUserRepo`, `PgRefreshTokenRepo`, and `seed_admin.rs`**

Never print passwords in `seed-admin` logs. Verify `cargo test --manifest-path backend/Cargo.toml -p infra` passes.

- [ ] **Step 5: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/Cargo.toml backend/Cargo.lock backend/crates/app/ backend/crates/infra/ backend/crates/api/src/bin/seed_admin.rs
git commit -m "feat(auth): add AuthService, Argon2id, JWT rotation, and seed-admin CLI"
git push -u origin feat/phase-1a-auth-service
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.

---

### Task 3: Auth REST API, Rate Limiter, OpenAPI & Frontend Login Flow

**Branch:** `feat/phase-1a-auth-api-ui`

**Files:**
- Modify: `backend/crates/api/Cargo.toml` (add `axum-extra` with `cookie`)
- Modify: `backend/crates/api/src/{lib.rs,config.rs,error.rs,openapi.rs,main.rs}`
- Replace `backend/crates/api/src/routes.rs` with `backend/crates/api/src/routes/{mod.rs,auth.rs}` (keep `build_router(health_service)` intact so Phase 0 `health_test.rs` stays green)
- Create: `backend/crates/api/src/middleware/{mod.rs,auth.rs,rate_limit.rs}`
- Modify: `.env.example`, `docker-compose.yml`
- Test: `backend/crates/api/tests/auth_api_test.rs`
- Regenerate: `docs/openapi.json`, `frontend/src/api/schema.d.ts`
- Modify: `frontend/package.json`, `frontend/package-lock.json` (add `react-hook-form`, `zod`, `@hookform/resolvers`)
- Modify: `frontend/src/api/client.ts`, `frontend/src/components/AppShell.tsx`, `frontend/src/components/AppShell.test.tsx`, `frontend/src/App.tsx`
- Create: `frontend/src/auth/{AuthContext.tsx,ProtectedRoute.tsx}`, `frontend/src/pages/LoginPage.tsx`
- Test: `frontend/src/auth/AuthRefresh.test.tsx`, `frontend/src/pages/LoginPage.test.tsx`

**Interfaces:**
- Consumes: `app::auth::AuthService`, `infra::security::*`, `infra::repos::*` (Task 2)
- Produces:
  - Extended `AppConfig`: `JWT_SECRET`, `JWT_ACCESS_TTL_SECS` (default `900`), `REFRESH_TOKEN_TTL_SECS` (default `604800`), `COOKIE_SECURE` (default `false`), `LOGIN_RATE_LIMIT_PER_MIN` (default `10`).
  - Cookies: `atrivona_access` & `atrivona_refresh` (`HttpOnly`, `SameSite=Lax`, `Path=/api/v1`, optional `Secure`).
  - Extractor: `api::middleware::auth::AuthUser(pub Actor)` (checks `Authorization: Bearer <jwt>` first, then `atrivona_access` cookie, then verifies `is_active = true` in Postgres; exported for Phases 1B–1D).
  - `AppState` struct (extensible by Phases 1B–1D).
  - Endpoints: `POST /api/v1/auth/login` (rate-limited), `POST /api/v1/auth/refresh`, `POST /api/v1/auth/logout`, `GET /api/v1/auth/me` (protected).
  - Frontend: `AuthProvider` / `useAuth()` (`user`, `isLoading`, `login`, `logout`), `ProtectedRoute`, `LoginPage`, single-flight `401` refresh interceptor on `apiClient` (`credentials: 'include'`, skips `/auth/login`, `/auth/refresh`, `/auth/logout`, `/health`).

- [ ] **Step 1: Extend `AppConfig` (+ unit tests), `.env.example`, and `docker-compose.yml`**

Ensure `AppConfig::from_env_map` rejects missing `JWT_SECRET` with explicit variable name.

- [ ] **Step 2: Write failing `backend/crates/api/tests/auth_api_test.rs` (pins Review Focus #1 & #2)**

Using `#[sqlx::test(migrations = "../../migrations")]` + `tower::ServiceExt::oneshot`:
- `login_sets_httponly_cookies_and_returns_user`
- `me_accepts_cookie_and_bearer_header_and_rejects_missing_with_401`
- `refresh_rotates_cookies_and_reuse_returns_401_token_reused`
- `logout_clears_cookies_and_revokes_token`
- `login_exceeding_rate_limit_returns_429`

Run: `cargo test --manifest-path backend/Cargo.toml -p api --test auth_api_test`
Expected: FAIL.

- [ ] **Step 3: Implement middleware, auth routes, error mapping, OpenAPI registration, and wire `main.rs`**

Sliding-window rate limiter uses `Arc<Mutex<HashMap<IpAddr, VecDeque<Instant>>>>` (60s window). Keep `build_router(health_service)` working alongside `build_app_router(state)`.
Run:
```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo fmt --manifest-path backend/Cargo.toml --all -- --check
cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path backend/Cargo.toml --workspace
cargo run --manifest-path backend/Cargo.toml --bin export-openapi -- docs/openapi.json
```
Expected: All exit `0`.

- [ ] **Step 4: Install frontend form deps and regenerate `frontend/src/api/schema.d.ts`**

```powershell
npm --prefix frontend install react-hook-form zod @hookform/resolvers
npm --prefix frontend run api:gen
```

- [ ] **Step 5: Write failing `AuthRefresh.test.tsx` and `LoginPage.test.tsx` (pins Review Focus #3)**

- `AuthRefresh.test.tsx`: `retries_once_after_single_flight_refresh_on_401` (2 concurrent `401`s trigger only **1** `POST /api/v1/auth/refresh` and both succeed); `stops_and_logs_out_when_refresh_returns_401` (no infinite loop; `/auth/refresh` called once).
- `LoginPage.test.tsx`: validates email via Zod; submits valid credentials → navigates to `/`; renders inline error on `401`.
Run: `npm --prefix frontend run test -- --run`
Expected: FAIL.

- [ ] **Step 6: Implement `client.ts` refresh middleware, `AuthContext`, `ProtectedRoute`, `LoginPage`, `AppShell` user badge & Logout button, and update `App.tsx` + `AppShell.test.tsx`**

Run: `powershell -ExecutionPolicy Bypass -File scripts/verify-ci-local.ps1`
Expected: exits `0` (all backend, OpenAPI drift, and frontend checks pass).

- [ ] **Step 7: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/ .env.example docker-compose.yml docs/openapi.json frontend/
git commit -m "feat(auth): wire auth REST API, rate limiting, and frontend login flow"
git push -u origin feat/phase-1a-auth-api-ui
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.
