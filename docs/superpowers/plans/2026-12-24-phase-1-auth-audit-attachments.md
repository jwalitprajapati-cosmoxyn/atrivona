# Phase 1 — Auth, Authorization Hook, Audit & Attachments (Rollup Index)

**Spec:** `docs/superpowers/specs/2026-12-24-atrivona-admin-design.md` *(Prerequisite: Phase 0 merged to `main`, `docs/superpowers/plans/2026-12-24-phase-0-walking-skeleton-ci.md`)*

Phase 1 is split into **4 small, vertical, independently mergeable sub-phase plans**. Execute them strictly in order (`1A → 1B → 1C → 1D`). When all four are merged to `main`, the resulting codebase is 100% equivalent to implementing all of Phase 1 at once — with zero lost contracts, tests, migrations, or UI features.

> **Git & GitHub Flow:** Ask for **explicit user permission before every `git commit`** (show branch, changed files summary, and proposed message). Push each branch to `origin`, open a Pull Request, and **squash-merge exclusively on GitHub** (never run local `git merge` into `main`). Sync local `main` with `git switch main && git pull --ff-only origin main` before starting the next sub-phase.

---

## Sub-Phase Plans

| Part | Plan File | Prerequisite | Tasks | Branch Prefix | Deliverable |
|---|---|---|---|---|---|
| **1A** | `docs/superpowers/plans/2026-12-24-phase-1a-auth-core.md` | Phase 0 merged to `main` | 3 | `feat/phase-1a-*` | `users` + `refresh_tokens` schema, Argon2id, HS256 JWT + rotating refresh cookies (reuse revocation), login rate limiter, `seed-admin` CLI, `/api/v1/auth/*`, `LoginPage`, `AuthContext`, `ProtectedRoute`, single-flight `401` refresh interceptor, Logout |
| **1B** | `docs/superpowers/plans/2026-12-24-phase-1b-audit-authorizer.md` | Phase 1A merged to `main` | 3 | `feat/phase-1b-*` | `domain::audit`, immutable `audit_logs` migration (DB trigger), `Authorizer` hook (RBAC deferred), `AuditService`, `insert_audit_log_tx`, `GET /api/v1/audit-logs`, slide-over `AuditDrawer` |
| **1C** | `docs/superpowers/plans/2026-12-24-phase-1c-users-management.md` | Phase 1B merged to `main` | 2 | `feat/phase-1c-*` | Transactional `UserService` + `PgUserUnitOfWork` (atomic audit + refresh revocation on deactivate), `GET/POST/PATCH /api/v1/users`, `UsersPage` at `/admin` |
| **1D** | `docs/superpowers/plans/2026-12-24-phase-1d-attachments-storage.md` | Phase 1C merged to `main` | 3 | `feat/phase-1d-*` | `domain::document`, `documents` migration, `DocumentService`, `LocalFsStorageClient`, `StubVirusScanner`, `HmacUrlSigner`, `/api/v1/documents/*` (`attachment` + `nosniff`), reusable `AttachmentUploader` |

---

## Cross-Part Interface Handoffs

```text
Phase 0 (health API, ErrorEnvelope, OpenAPI pipeline, CI)
  └── 1A: users/refresh_tokens, AuthUser extractor, AppState, client.ts 401 refresh
        └── 1B: audit_logs (+ trigger), insert_audit_log_tx, Authorizer trait on AppState
              └── 1C: UserService + PgUserUnitOfWork + UsersPage (uses 1A + 1B)
                    └── 1D: DocumentService + LocalFsStorageClient + AttachmentUploader (uses 1A + 1B)
```

---

## End-of-Phase-1 Equivalence Checklist

After **1A, 1B, 1C, and 1D** are all merged to `main`:
- [ ] Migrations applied cleanly: `20261224000002_create_users_and_refresh_tokens.sql`, `20261224000003_create_audit_logs.sql`, `20261224000004_create_documents.sql`.
- [ ] All 11 Phase 1 endpoints live and present in `docs/openapi.json` & `frontend/src/api/schema.d.ts`:
  - `POST /api/v1/auth/login`, `POST /api/v1/auth/refresh`, `POST /api/v1/auth/logout`, `GET /api/v1/auth/me`
  - `GET /api/v1/audit-logs`
  - `GET /api/v1/users`, `POST /api/v1/users`, `PATCH /api/v1/users/{id}`
  - `POST /api/v1/documents`, `POST /api/v1/documents/{id}/download-url`, `GET /api/v1/documents/{id}/download`
- [ ] All 5 Phase 1 security/integrity invariants verified by automated tests: refresh reuse family revocation (`401 TOKEN_REUSED`), Postgres `audit_logs` immutability trigger + rollback atomicity, upload spoof/traversal/10 MB/EICAR defense + orphan-blob cleanup, HMAC signed URL tamper/expiry rejection + `attachment`/`nosniff` headers, and non-looping frontend `401` refresh + immediate deactivation lockout.
- [ ] Local-only `seed-admin` CLI available to bootstrap the first `admin` user.
- [ ] `powershell -ExecutionPolicy Bypass -File scripts/verify-ci-local.ps1` exits `0`.
