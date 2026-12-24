# Atrivona Engineering Rules (`AGENTS.md`)

These rules apply to all human contributors and coding agents working in this repository.

## 1. Git, Approval & GitHub-Only PR Flow
- **Permission before every commit:** Never run `git commit` without explicit user approval. Before each commit, show the target branch, changed files summary, and proposed Conventional Commit message, and wait for the user's go-ahead.
- **GitHub-only PR & merge flow:** Never commit directly to `main` and never merge branches into `main` locally (`git merge`). Every change (code, specs, plans, chores) goes on a short-lived branch, pushes to `origin` after commit approval, opens a Pull Request on GitHub, passes GitHub Actions CI, and is **merged exclusively on GitHub** (squash merge). After a PR merges on GitHub, sync local `main` with `git switch main && git pull --ff-only origin main`.
- **Conventional Commits:** Use `type(scope): description` (e.g., `feat(api): add health endpoint`, `chore(repo): add foundation docs`).
- **PR Linking:** Every PR must reference its Story ID (`US-xx`) and link the relevant spec/plan in `docs/superpowers/`.

## 2. Test-Driven Development (TDD)
- Follow strict **Red → Green → Refactor** for all runtime behavior:
  1. **Red:** Write a failing test first and observe it fail for the expected reason.
  2. **Green:** Write the minimal production code to make the test pass.
  3. **Refactor:** Clean up while keeping all tests green.
- **Never skip, weaken, or delete failing tests** to make a build pass. Fix the underlying defect or update tests only when requirements explicitly change.

## 3. Rust Backend Standards (`backend/`)
- **No floating-point money:** Never use `f64` or `f32` for currency, prices, balances, or financial calculations. Use integer minor units (e.g., `i64`) or `rust_decimal::Decimal`.
- **No runtime panics:** Never use `.unwrap()` or `.expect()` on runtime code paths (`crates/*`, `apps/*`). Propagate errors with `?` and typed errors (`thiserror` / `anyhow` at binary boundaries). (`unwrap()`/`expect()` is permitted only inside `#[cfg(test)]` / integration tests.)
- **Pure domain layer:** `crates/domain` must remain pure business logic with **zero I/O** (no database, network, filesystem, clock, or env access).
- **Windows PowerShell note:** When invoking Rust/Cargo tools on Windows PowerShell, prepend Cargo to `PATH` in the command:
  ```powershell
  $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
  ```

## 4. API & Frontend Contract
- **OpenAPI drift is forbidden:** Backend `utoipa` annotations are the single source of truth for the API contract. Whenever API routes, schemas, or status codes change, regenerate the OpenAPI spec and frontend TypeScript client types before committing. CI runs an `openapi-drift` check and fails on any mismatch.
- Keep `VITE_API_BASE_URL` as an origin prefix (empty by default for `/api` proxy) because OpenAPI paths already include `/api/v1/*`.

## 5. Verification Before Completion
- Run the relevant local checks (`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, frontend typecheck/lint/build, and `docker compose config --quiet` when compose files change) before committing or requesting review.
