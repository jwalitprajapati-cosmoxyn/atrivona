# Phase 0 — Walking Skeleton & CI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stand up the local Atrivona monorepo foundation (Rust modular monolith workspace, React + TypeScript admin shell, OpenAPI-to-TypeScript client generation, Docker Compose stack, and GitHub Actions CI) with a TDD-verified `/api/v1/health` endpoint checking PostgreSQL and Redis.

**Architecture:** Five-crate Rust Cargo workspace (`domain`, `app`, `infra`, `api`, `worker`) paired with a Vite React + TypeScript frontend consuming a generated OpenAPI client (`utoipa` → `openapi-typescript` + `openapi-fetch`), running locally on Docker Compose (`postgres:16-alpine`, `redis:7-alpine`, `api`, `worker`, `web`) and gated by GitHub Actions CI.

**Tech Stack:** Rust 1.100+ (Axum, Tokio, Tower, SQLx 0.9, `redis`, `utoipa`, `thiserror`, `tracing`, `serde`), React + TypeScript + Vite (React Router, TanStack Query, `openapi-typescript`, `openapi-fetch`, Vitest, React Testing Library, MSW, ESLint), PostgreSQL 16, Redis 7, Docker Compose, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-24-atrivona-admin-design.md`

---

## Global Constraints

- Strict TDD (`Red → Green → Refactor`) on every behavior; never skip, weaken, or delete tests.
- Never commit directly to `main` or merge into `main` locally. Each task targets a short-lived feature branch with Conventional Commits (`chore(...)`, `test(...)`, `feat(...)`, `ci(...)`). Before **every** `git commit`, show the target branch, changed files summary, and proposed Conventional Commit message, then wait for explicit user approval. After approval, commit locally, push the branch to `origin`, open a PR on GitHub, and squash-merge only on GitHub after CI passes. After each GitHub merge, sync local `main` with `git switch main && git pull --ff-only origin main`.
- Zero `unwrap()` / `expect()` on runtime code paths; typed errors map to uniform JSON `ErrorEnvelope { code, message, field_errors?, request_id }`.
- Zero `f64` / `f32` for money (enforced in `AGENTS.md` from Day 1).
- `crates/domain` must stay pure (zero I/O, zero SQLx/Axum/Redis dependencies).
- OpenAPI schema (`docs/openapi.json`) and generated TS client (`frontend/src/api/schema.d.ts`) must never drift.
- Windows PowerShell note: prepend `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"` in terminal sessions where `%USERPROFILE%\.cargo\bin` is not yet inherited (`rustc 1.100.1`, `cargo 1.100.1`, `sqlx-cli 0.9.1` are installed there).
- Local datastore & CI note: Docker Desktop must be running for live `docker compose up` and `docker-build` checks; `gh auth login` and a GitHub remote must be configured before pushing PRs.

## Review Focus

1. **Unreachable DB or Redis hangs `/api/v1/health` indefinitely:** `LiveReadinessProbe` must enforce a 2-second timeout per dependency and return `DependencyStatus::Down` so `/api/v1/health` responds `503` quickly rather than hanging. *(Pinned in Task 2, Step 3)*
2. **Unknown `/api/v1/*` routes return plain-text Axum 404 instead of JSON `ErrorEnvelope`:** Fallback handler on `build_router` must emit HTTP `404` JSON `{ code: "NOT_FOUND", message, request_id }`. *(Pinned in Task 2, Step 4)*
3. **Missing or invalid env vars (`DATABASE_URL`, `REDIS_URL`, `API_PORT`, `APP_ENV`) panic via `unwrap()`:** Typed `AppConfig::from_env()` and `WorkerConfig::from_env()` must return `Result<_, ConfigError>` naming the missing or invalid variable. *(Pinned in Task 2, Step 3)*
4. **Frontend `AppShell` crashes on HTTP `503` degraded health or total network failure:** `AppShell` must render `API Degraded` on `503` and `API Unreachable` on network error without crashing. *(Pinned in Task 3, Step 1)*
5. **Rust OpenAPI schema changes silently drift from `docs/openapi.json` / `frontend/src/api/schema.d.ts`:** Automated drift check in `.github/workflows/ci.yml` and `scripts/verify-ci-local.ps1` must fail with non-zero exit when regenerated files differ. *(Pinned in Task 5, Step 2)*

---

## File Structure

| Path | Responsibility |
|---|---|
| `AGENTS.md` | Repo-wide AI & developer engineering rules (TDD, Git flow, money/error invariants, crate boundaries) |
| `.editorconfig`, `.gitignore`, `.env.example` | Consistent formatting, ignored build/env artifacts, documented local env defaults |
| `.github/pull_request_template.md` | PR checklist (story ID, spec/plan link, test evidence, migration/rollback note) |
| `docs/github-branch-protection.md` | Exact GitHub branch protection settings for solo developer workflow |
| `docker-compose.yml` | Local `postgres`, `redis` (Task 1), plus `api`, `worker`, `web` (Task 4) |
| `backend/Cargo.toml`, `backend/rustfmt.toml` | Cargo workspace definition (5 crates) and formatting rules |
| `backend/migrations/20261224000001_init_baseline.sql` | Baseline SQLx migration ensuring migration runner executes cleanly |
| `backend/crates/domain/` | Pure domain types: `DependencyStatus`, `HealthStatus`, `aggregate_health` |
| `backend/crates/app/` | `ReadinessProbe` trait, `HealthReport`, `HealthService<P>` |
| `backend/crates/infra/` | `LiveReadinessProbe` (Postgres `SELECT 1` + Redis `PING` with configurable timeout) |
| `backend/crates/api/` | `AppConfig`, `ErrorEnvelope` / `ApiError`, Axum `build_router`, `utoipa` `ApiDoc`, `main.rs`, `bin/export_openapi.rs`, `tests/health_test.rs` |
| `backend/crates/worker/` | `WorkerConfig` and async worker entrypoint skeleton (graceful Ctrl-C shutdown) |
| `docs/openapi.json` | Exported OpenAPI 3.x spec generated by `export-openapi` |
| `frontend/package.json`, `tsconfig.json`, `vite.config.ts`, `eslint.config.js`, `index.html` | Vite React + TS build, lint, typecheck, Vitest, and OpenAPI codegen config |
| `frontend/src/styles/tokens.css` | Exact design tokens from Spec Appendix B |
| `frontend/src/api/schema.d.ts`, `frontend/src/api/client.ts` | Generated OpenAPI TypeScript types + typed `openapi-fetch` client and `fetchHealth()` |
| `frontend/src/components/AppShell.tsx`, `AppShell.test.tsx` | Sticky sidebar + topbar shell with live API health badge and MSW-backed tests |
| `frontend/src/pages/PlaceholderPage.tsx`, `App.tsx`, `main.tsx`, `test/setup.ts` | Routes matching the 5 core dashboards + Master Data + Admin placeholders |
| `backend/Dockerfile`, `backend/.dockerignore` | Multi-stage Rust build (`api` and `worker` targets, non-root runtime user) |
| `frontend/Dockerfile`, `frontend/nginx.conf`, `frontend/.dockerignore` | Multi-stage Vite build served by Nginx with SPA fallback and `/api/` reverse proxy |
| `.github/workflows/ci.yml` | CI jobs: `backend-check`, `frontend-check`, `openapi-drift`, `docker-build` |
| `scripts/verify-ci-local.ps1` | Local PowerShell parity runner mirroring all non-Docker CI checks |

---

### Task 1: Repository Foundation, Dev Rules & Local Datastore Compose

**Branch:** `chore/phase-0-repo-foundation`

**Files:**
- Create: `AGENTS.md`
- Create: `.editorconfig`
- Create: `.gitignore`
- Create: `.env.example`
- Create: `.github/pull_request_template.md`
- Create: `docs/github-branch-protection.md`
- Create: `docker-compose.yml`

**Interfaces:**
- Consumes: Spec §§3, 8, 10, Appendix B
- Produces: Local Postgres (`127.0.0.1:5432`, db/user/pass `atrivona`/`atrivona`/`atrivona_local`), Redis (`127.0.0.1:6379`), `.env.example` contract (`APP_ENV`, `DATABASE_URL`, `REDIS_URL`, `API_HOST`, `API_PORT`, `WORKER_HEARTBEAT_SECS`, `VITE_API_BASE_URL`), and repo governance files.

- [ ] **Step 1: Create branch `chore/phase-0-repo-foundation`**

Run: `git switch -c chore/phase-0-repo-foundation`
Expected: Switched to a new branch `chore/phase-0-repo-foundation`.

- [ ] **Step 2: Write `AGENTS.md`, `.editorconfig`, `.gitignore`, `.env.example`, `.github/pull_request_template.md`, and `docs/github-branch-protection.md`**

Exact rules/values to encode:
- `AGENTS.md`: require explicit user approval before every commit; never commit directly to `main` or merge into `main` locally; push branches and open PRs on GitHub, then squash-merge there after CI passes; strict TDD (`Red → Green → Refactor`); never skip/weaken/delete failing tests; zero `f64`/`f32` for money; zero `unwrap()`/`expect()` on runtime paths; `crates/domain` stays pure (no I/O); OpenAPI drift forbidden; Conventional Commits; link story ID (`US-xx`) + spec/plan in PRs; Windows cargo PATH note.
- `.editorconfig`: UTF-8, LF, final newline, trim trailing whitespace, 4 spaces for `*.rs`, 2 spaces for `*.ts`, `*.tsx`, `*.json`, `*.yml`, `*.yaml`, `*.css`.
- `.gitignore`: ignore `backend/target/`, `frontend/node_modules/`, `frontend/dist/`, `.env`, `.env.local`, `*.log`, `.DS_Store`, `Thumbs.db`.
- `.env.example`: `APP_ENV=local`, `DATABASE_URL=postgres://atrivona:atrivona_local@127.0.0.1:5432/atrivona`, `REDIS_URL=redis://127.0.0.1:6379`, `API_HOST=0.0.0.0`, `API_PORT=8080`, `WORKER_HEARTBEAT_SECS=30`, `RUST_LOG=info`, `VITE_API_BASE_URL=/api/v1`.
- `.github/pull_request_template.md`: Story ID (`US-xx`), Spec/Plan link, What & Why, Test evidence (Red/Green summary + CI), Migration/Rollback note, UI screenshot (if applicable), Checklist (no `f64` money, no runtime `unwrap()`, OpenAPI regenerated if API changed).
- `docs/github-branch-protection.md`: step-by-step GitHub Settings → Rules/Branches checklist for `main` (require PR, require checks `backend-check`, `frontend-check`, `openapi-drift`, `docker-build`, allow Squash and merge only, auto-delete head branches, block force-push).

- [ ] **Step 3: Write `docker-compose.yml` with `postgres` and `redis` services**

Services:
- `postgres`: image `postgres:16-alpine`, env `POSTGRES_DB=atrivona`, `POSTGRES_USER=atrivona`, `POSTGRES_PASSWORD=atrivona_local`, port `5432:5432`, volume `pg_data:/var/lib/postgresql/data`, healthcheck `["CMD-SHELL", "pg_isready -U atrivona -d atrivona"]` (`interval: 5s`, `timeout: 5s`, `retries: 10`).
- `redis`: image `redis:7-alpine`, port `6379:6379`, volume `redis_data:/data`, healthcheck `["CMD", "redis-cli", "ping"]` (`interval: 5s`, `timeout: 3s`, `retries: 10`).

- [ ] **Step 4: Validate Compose configuration**

Run: `docker compose config --quiet`
Expected: exit code `0` with no errors. *(If Docker Desktop is running, also verify `docker compose up -d postgres redis && docker compose ps` shows both `healthy`.)*

- [ ] **Step 5: Commit**

```bash
git add -- AGENTS.md .editorconfig .gitignore .env.example .github/pull_request_template.md docs/github-branch-protection.md docker-compose.yml
# Before every commit: present the branch, changed-files summary, and proposed
# Conventional Commit message to the user, and wait for explicit approval.
git commit -m "chore(repo): add foundation docs, rules, and local datastore compose"
git push -u origin chore/phase-0-repo-foundation
```
Continue the remaining Phase 0 tasks on this branch. Ask for explicit approval before each subsequent commit and push the approved commits to this same branch. After Task 5 is complete, open one PR on GitHub, wait for CI, and squash-merge there. Never merge into `main` locally. After the GitHub merge, run `git switch main && git pull --ff-only origin main`.

---

### Task 2: Rust Cargo Workspace, Pure Domain, Health API & Worker Skeleton

**Branch:** `feat/phase-0-backend-skeleton` (branched from `main` or stacked cleanly if local-only before GitHub remote setup)

**Files:**
- Create: `backend/Cargo.toml`
- Create: `backend/rustfmt.toml`
- Create: `backend/migrations/20261224000001_init_baseline.sql`
- Create: `backend/crates/domain/Cargo.toml`, `backend/crates/domain/src/lib.rs`
- Create: `backend/crates/app/Cargo.toml`, `backend/crates/app/src/lib.rs`, `backend/crates/app/src/health.rs`
- Create: `backend/crates/infra/Cargo.toml`, `backend/crates/infra/src/lib.rs`, `backend/crates/infra/src/probe.rs`
- Create: `backend/crates/api/Cargo.toml`, `backend/crates/api/src/lib.rs`, `backend/crates/api/src/config.rs`, `backend/crates/api/src/error.rs`, `backend/crates/api/src/routes.rs`, `backend/crates/api/src/openapi.rs`, `backend/crates/api/src/main.rs`, `backend/crates/api/src/bin/export_openapi.rs`
- Test: `backend/crates/api/tests/health_test.rs`
- Create: `backend/crates/worker/Cargo.toml`, `backend/crates/worker/src/lib.rs`, `backend/crates/worker/src/config.rs`, `backend/crates/worker/src/main.rs`
- Output artifact: `docs/openapi.json` (generated by `export-openapi`)

**Interfaces:**
- Consumes: `.env.example` env var names from Task 1
- Produces:
  - `domain::DependencyStatus` (`Up | Down`), `domain::HealthStatus` (`Ok | Degraded`), `domain::aggregate_health(db: DependencyStatus, redis: DependencyStatus) -> HealthStatus`
  - `app::health::ReadinessProbe` trait (`async fn check_postgres(&self) -> DependencyStatus`, `async fn check_redis(&self) -> DependencyStatus`), `app::health::HealthReport { status: HealthStatus, postgres: DependencyStatus, redis: DependencyStatus }`, `app::health::HealthService<P>` (`pub async fn check(&self) -> HealthReport`)
  - `infra::probe::LiveReadinessProbe::new(pg_pool: PgPool, redis_client: redis::Client, timeout: Duration) -> Self`
  - `api::config::AppConfig::from_env_map(get: impl Fn(&str) -> Option<String>) -> Result<AppConfig, ConfigError>` and `from_env()`
  - `api::error::ErrorEnvelope { code: String, message: String, field_errors: Option<BTreeMap<String, Vec<String>>>, request_id: String }`
  - `api::routes::build_router<P: ReadinessProbe + Send + Sync + 'static>(health_service: Arc<HealthService<P>>) -> axum::Router`
  - `api::openapi::ApiDoc::openapi() -> utoipa::openapi::OpenApi` (registers path `/api/v1/health` and schemas `DependencyStatus`, `HealthStatus`, `HealthReport`, `ErrorEnvelope`)
  - HTTP `GET /api/v1/health` → `200` (`Ok`) or `503` (`Degraded`) JSON `HealthReport`
  - HTTP `GET /api/v1/openapi.json` → `200` JSON OpenAPI 3.x document
  - Binary `export-openapi <output-path>` writes formatted JSON to `<output-path>`
  - `worker::config::WorkerConfig::from_env_map(get: impl Fn(&str) -> Option<String>) -> Result<WorkerConfig, ConfigError>` and `from_env()`

*(All workspace Cargo dependencies are pinned in `backend/Cargo.toml`; pick compatible current stable versions at execution time with `axum`, `tokio`, `tower`, `tower-http`, `sqlx` (`runtime-tokio`, `postgres`, `tls-rustls`, `migrate`), `redis` (`tokio-comp`), `serde`, `serde_json`, `utoipa`, `thiserror`, `tracing`, `tracing-subscriber`, `uuid`, `dotenvy`, `async-trait`.)*

- [ ] **Step 1: Scaffold workspace manifests, `rustfmt.toml`, baseline migration, and empty crate `lib.rs`/`main.rs` files**

Ensure `backend/crates/domain/Cargo.toml` has ONLY `serde` and `utoipa` (zero `tokio`, `sqlx`, `axum`, `redis`). Add `backend/migrations/20261224000001_init_baseline.sql` containing a comment + `SELECT 1;` (or empty-table-free idempotent `CREATE EXTENSION IF NOT EXISTS "pgcrypto";` if Postgres UUID helpers are desired).

- [ ] **Step 2: Write failing domain tests (`backend/crates/domain/src/lib.rs`)**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_health_is_ok_only_when_both_dependencies_are_up() {
        assert_eq!(aggregate_health(DependencyStatus::Up, DependencyStatus::Up), HealthStatus::Ok);
        assert_eq!(aggregate_health(DependencyStatus::Down, DependencyStatus::Up), HealthStatus::Degraded);
        assert_eq!(aggregate_health(DependencyStatus::Up, DependencyStatus::Down), HealthStatus::Degraded);
        assert_eq!(aggregate_health(DependencyStatus::Down, DependencyStatus::Down), HealthStatus::Degraded);
    }
}
```

Run: `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"; cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: FAIL (cannot find `aggregate_health`, `DependencyStatus`, `HealthStatus`).

- [ ] **Step 3: Implement `domain` types & `aggregate_health`, then re-run `domain` tests**

Derive `Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema` with `#[serde(rename_all = "snake_case")]`.
Run: `cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: PASS.

- [ ] **Step 4: Write failing `app` tests, implement `ReadinessProbe` / `HealthReport` / `HealthService`, and pass**

In `backend/crates/app/src/health.rs`: test `health_service_reports_ok_when_probe_up` and `health_service_reports_degraded_when_postgres_down` using a local `FakeProbe`.
Run test → FAIL → implement → Run `cargo test --manifest-path backend/Cargo.toml -p app` → PASS.

- [ ] **Step 5: Write failing `infra` timeout test (Review Focus #1) & `api`/`worker` config tests (Review Focus #3), implement, and pass**

- In `backend/crates/infra/src/probe.rs`: test `live_probe_times_out_and_reports_down_for_unreachable_endpoints` using `PgPoolOptions::new().acquire_timeout(...).connect_lazy("postgres://127.0.0.1:1/nonexistent")` + `redis::Client::open("redis://127.0.0.1:1")` + `Duration::from_millis(200)`, asserting both checks return `DependencyStatus::Down` within `1500ms`.
- In `backend/crates/api/src/config.rs`: test `from_env_map_fails_when_database_url_missing`, `from_env_map_fails_on_invalid_api_port`, and `from_env_map_parses_valid_config` (asserting error contains the offending variable name).
- In `backend/crates/worker/src/config.rs`: test `from_env_map_fails_when_redis_url_missing` and `from_env_map_parses_valid_worker_config`.
Run `cargo test --manifest-path backend/Cargo.toml -p infra -p api --lib` & `-p worker --lib` → FAIL → implement → PASS.

- [ ] **Step 6: Write failing API integration tests (`backend/crates/api/tests/health_test.rs`) (including Review Focus #2)**

Using `tower::ServiceExt::oneshot`:
- `health_returns_200_when_postgres_and_redis_are_up`: asserts status `200` and body `{"status":"ok","postgres":"up","redis":"up"}`.
- `health_returns_503_when_postgres_is_down`: asserts status `503` and body `{"status":"degraded","postgres":"down","redis":"up"}`.
- `health_returns_503_when_redis_is_down`: asserts status `503` and body `{"status":"degraded","postgres":"up","redis":"down"}`.
- `unknown_route_returns_json_error_envelope_404`: requests `GET /api/v1/does-not-exist`, asserts status `404`, `code == "NOT_FOUND"`, non-empty `message` and `request_id`.
- `openapi_endpoint_includes_health_path`: requests `GET /api/v1/openapi.json`, asserts status `200` and `json["paths"]["/api/v1/health"]["get"]` exists.

Run: `cargo test --manifest-path backend/Cargo.toml -p api --test health_test`
Expected: FAIL.

- [ ] **Step 7: Implement `error.rs`, `routes.rs`, `openapi.rs`, `main.rs`, `bin/export_openapi.rs`, and `worker/src/main.rs`**

Wire `TraceLayer`, `x-request-id` generation/propagation middleware, JSON fallback handler (`404` `ErrorEnvelope`), `GET /api/v1/health`, `GET /api/v1/openapi.json`, and `export-openapi` binary writing pretty-printed JSON from `ApiDoc::openapi()`.

- [ ] **Step 8: Run full backend verification & export `docs/openapi.json`**

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo fmt --manifest-path backend/Cargo.toml --all -- --check
cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path backend/Cargo.toml --workspace
cargo run --manifest-path backend/Cargo.toml --bin export-openapi -- docs/openapi.json
```
Expected: All commands exit `0`; `docs/openapi.json` exists and contains `"/api/v1/health"`.

- [ ] **Step 9: Commit**

Before committing, show the branch, changed-files summary, and proposed message and wait for explicit user approval.

```bash
git add -- backend/ docs/openapi.json
git commit -m "feat(backend): scaffold workspace, health endpoint, worker, and OpenAPI export"
git push origin chore/phase-0-repo-foundation
```

---

### Task 3: Frontend Admin Shell & OpenAPI Typed Client

**Branch:** `feat/phase-0-frontend-skeleton`

**Files:**
- Create: `frontend/package.json`, `frontend/package-lock.json`, `frontend/tsconfig.json`, `frontend/vite.config.ts`, `frontend/eslint.config.js`, `frontend/index.html`
- Create: `frontend/src/styles/tokens.css`
- Create: `frontend/src/api/schema.d.ts` *(generated)*
- Create: `frontend/src/api/client.ts`
- Create: `frontend/src/components/AppShell.tsx`
- Create: `frontend/src/pages/PlaceholderPage.tsx`
- Create: `frontend/src/App.tsx`, `frontend/src/main.tsx`, `frontend/src/test/setup.ts`
- Test: `frontend/src/components/AppShell.test.tsx`

**Interfaces:**
- Consumes: `docs/openapi.json` (Task 2)
- Produces:
  - npm scripts: `dev`, `build`, `lint`, `typecheck`, `test`, `api:gen` (`openapi-typescript ../docs/openapi.json -o src/api/schema.d.ts`)
  - `frontend/src/api/client.ts`: `apiClient` (`createClient<paths>({ baseUrl: import.meta.env.VITE_API_BASE_URL || '/api/v1' })`), `HealthResult` (`{ state: 'healthy' | 'degraded' | 'unreachable'; report?: HealthReport }`), `fetchHealth(): Promise<HealthResult>`
  - `AppShell` sidebar routes: `/` (Super-Dashboard), `/rfqs` (RFQ Dashboard), `/vendors` (Vendor Dashboard), `/freight` (Freight-Forwarder), `/orders` (Order & OP), `/master-data` (Master Data), `/admin` (Admin)

- [ ] **Step 1: Initialize `frontend/` configs, install packages, generate `schema.d.ts`, and implement `src/api/client.ts`**

Install dependencies: `react`, `react-dom`, `react-router-dom`, `@tanstack/react-query`, `openapi-fetch`.
Install devDependencies: `typescript`, `vite`, `@vitejs/plugin-react`, `openapi-typescript`, `vitest`, `jsdom`, `@testing-library/react`, `@testing-library/jest-dom`, `@testing-library/user-event`, `msw`, `eslint`, `@eslint/js`, `typescript-eslint`, `eslint-plugin-react-hooks`, `eslint-plugin-react-refresh`, `@types/react`, `@types/react-dom`.
Configure Vite dev proxy: `/api` → `http://127.0.0.1:8080`.
Run: `npm --prefix frontend run api:gen`
Expected: `frontend/src/api/schema.d.ts` generated with `paths["/api/v1/health"]`.

- [ ] **Step 2: Write failing `frontend/src/components/AppShell.test.tsx` (including Review Focus #4)**

Test cases using MSW (`setupServer`) + `MemoryRouter` + fresh `QueryClient` (`retry: false`):
- `renders_brand_and_primary_navigation_links`: asserts `"Atrivona Global"` and links for all 7 nav routes are present.
- `shows_api_healthy_badge_on_200`: MSW returns `200` `{ status: 'ok', postgres: 'up', redis: 'up' }` → awaits `"API Healthy"`.
- `shows_api_degraded_badge_on_503`: MSW returns `503` `{ status: 'degraded', postgres: 'down', redis: 'up' }` → awaits `"API Degraded"`.
- `shows_api_unreachable_badge_on_network_error`: MSW returns `HttpResponse.error()` → awaits `"API Unreachable"` without throwing.
- `switches_page_heading_on_nav_click`: clicks `"RFQ Dashboard"` link → asserts heading updates to `"RFQ Dashboard"`.

Run: `npm --prefix frontend run test -- --run`
Expected: FAIL (`AppShell` not implemented).

- [ ] **Step 3: Implement `tokens.css`, `AppShell.tsx`, `PlaceholderPage.tsx`, `App.tsx`, `main.tsx`, and `test/setup.ts`**

Use exact CSS color tokens from Spec Appendix B (`--bg: #F6F8FB`, `--surface: #FFFFFF`, `--border: #E4E9F2`, `--text: #1E293B`, `--muted: #64748B`, `--primary: #1E3A5F`, `--success: #16A34A`, `--warning: #D97706`, `--danger: #DC2626`, `--info: #2563EB`, `--purple: #7C3AED`).

- [ ] **Step 4: Run all frontend checks**

```powershell
npm --prefix frontend run test -- --run
npm --prefix frontend run typecheck
npm --prefix frontend run lint
npm --prefix frontend run build
```
Expected: All 4 commands exit `0`.

- [ ] **Step 5: Commit**

Before committing, show the branch, changed-files summary, and proposed message and wait for explicit user approval.

```bash
git add -- frontend/
git commit -m "feat(frontend): scaffold admin shell and typed OpenAPI health client"
git push origin chore/phase-0-repo-foundation
```

---

### Task 4: Multi-Stage Dockerfiles & Full-Stack Local Compose

**Branch:** `chore/phase-0-docker`

**Files:**
- Create: `backend/Dockerfile`
- Create: `backend/.dockerignore`
- Create: `frontend/Dockerfile`
- Create: `frontend/nginx.conf`
- Create: `frontend/.dockerignore`
- Modify: `docker-compose.yml`

**Interfaces:**
- Consumes: Task 1 Compose (`postgres`, `redis`), Task 2 Rust workspace (`api`, `worker`), Task 3 Vite app
- Produces: Full-stack local Compose exposing Web on `http://localhost:5173` (proxying `/api/` → `http://api:8080/api/`) and API on `http://localhost:8080`

- [ ] **Step 1: Create `backend/Dockerfile`, `backend/.dockerignore`, `frontend/Dockerfile`, `frontend/nginx.conf`, and `frontend/.dockerignore`**

- `backend/Dockerfile`: multi-stage build using `rust:1-bookworm` builder compiling `--release --bin api --bin worker`, separate runtime targets `api` and `worker` on `debian:bookworm-slim` with `ca-certificates` and non-root user `appuser`.
- `frontend/Dockerfile`: multi-stage build using `node:24-alpine` (`npm ci && npm run build`) → `nginx:alpine` copying `dist/` and `nginx.conf`.
- `frontend/nginx.conf`: serves SPA with `try_files $uri /index.html;` and proxies `location /api/` to `http://api:8080`.

- [ ] **Step 2: Extend `docker-compose.yml` with `api`, `worker`, and `web` services**

- `api`: builds `./backend` target `api`, env pointing to `postgres:5432` and `redis:6379`, `depends_on` healthy `postgres` & `redis`, port `8080:8080`.
- `worker`: builds `./backend` target `worker`, same datastore env, `depends_on` healthy `postgres` & `redis`.
- `web`: builds `./frontend`, `depends_on: [api]`, port `5173:80`.

- [ ] **Step 3: Validate Compose config (and live stack if Docker Desktop is running)**

Run: `docker compose config --quiet`
Expected: exit code `0`.
*(When Docker Desktop is running: `docker compose up --build -d` then `Invoke-RestMethod http://localhost:8080/api/v1/health` returns `{ status = "ok"; postgres = "up"; redis = "up" }` and `http://localhost:5173` serves the admin shell.)*

- [ ] **Step 4: Commit**

Before committing, show the branch, changed-files summary, and proposed message and wait for explicit user approval.

```bash
git add -- backend/Dockerfile backend/.dockerignore frontend/Dockerfile frontend/nginx.conf frontend/.dockerignore docker-compose.yml
git commit -m "chore(docker): add multi-stage Dockerfiles and full-stack local compose"
git push origin chore/phase-0-repo-foundation
```

---

### Task 5: GitHub Actions CI Workflow & Local CI Parity Script

**Branch:** `ci/phase-0-github-actions`

**Files:**
- Create: `.github/workflows/ci.yml`
- Create: `scripts/verify-ci-local.ps1`

**Interfaces:**
- Consumes: Task 2 backend checks + `export-openapi`, Task 3 frontend scripts + `api:gen`, Task 4 Dockerfiles
- Produces: GitHub Actions workflow matching Spec §10 verbatim (`backend-check`, `frontend-check`, `openapi-drift`, `docker-build`) + local Windows parity runner

- [ ] **Step 1: Write `.github/workflows/ci.yml`**

Triggers: `pull_request` targeting `main`, `push` targeting `main`. Jobs:
1. `backend-check` (services: `postgres:16-alpine` + `redis:7-alpine` with healthchecks):
   - `cargo fmt --manifest-path backend/Cargo.toml --all -- --check`
   - `cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings`
   - `cargo test --manifest-path backend/Cargo.toml --workspace`
   - `SQLX_OFFLINE=true cargo check --manifest-path backend/Cargo.toml --workspace --all-targets` *(note: add `.sqlx/` when first compile-time `sqlx::query!` macro lands in Phase 1; document cleanly in step comment)*
2. `frontend-check`: `npm ci`, `npm run lint`, `npm run typecheck`, `npm run test -- --run`, `npm run build` in `frontend/`.
3. `openapi-drift`: runs `export-openapi` and `openapi-typescript` to temp files and diffs against committed `docs/openapi.json` and `frontend/src/api/schema.d.ts` (so drift fails even if someone edited the committed file directly).
4. `docker-build`: builds `backend` (`api` & `worker` targets) and `frontend` Docker images with BuildKit cache.

- [ ] **Step 2: Write `scripts/verify-ci-local.ps1` and verify OpenAPI drift detection (Review Focus #5)**

`scripts/verify-ci-local.ps1`: prepends `%USERPROFILE%\.cargo\bin`, runs backend fmt/clippy/test/check (`SQLX_OFFLINE=true`), exports OpenAPI and TS client to temp files and compares them byte-for-byte against `docs/openapi.json` and `frontend/src/api/schema.d.ts` (failing non-zero on mismatch and deleting temp files in `finally`), and runs frontend lint/typecheck/test/build. Uses `$ErrorActionPreference = 'Stop'` and checks `$LASTEXITCODE` after every native command.

Run: `powershell -ExecutionPolicy Bypass -File scripts/verify-ci-local.ps1`
Expected: exits `0` with all checks green.
Drift probe: temporarily edit a field in `docs/openapi.json`, re-run the script (or drift step), confirm it exits non-zero reporting drift, then restore `docs/openapi.json`.

- [ ] **Step 3: Commit**

Before committing, show the branch, changed-files summary, and proposed message and wait for explicit user approval.

```bash
git add -- .github/workflows/ci.yml scripts/verify-ci-local.ps1
git commit -m "ci: add GitHub Actions workflow and local CI parity script"
git push origin chore/phase-0-repo-foundation
```
Then open one PR on GitHub for Phase 0 and squash-merge there after CI passes; sync local `main` with `git switch main && git pull --ff-only origin main`.
