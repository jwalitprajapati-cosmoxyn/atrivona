# Phase 1 — Auth, Authorization Hook, Audit & Attachments Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver session authentication (Argon2id + JWT access / rotating refresh cookies + login rate limiting), basic user management with a central `Authorizer` policy hook (fine-grained RBAC deferred), immutable transactional `AuditService` logging on every write, validated local file attachments with HMAC-signed download URLs, and the matching Login, Users, Audit Log Drawer, and Attachment Uploader UI.

**Architecture:** Extends the Phase 0 five-crate Rust workspace (`domain`, `app`, `infra`, `api`, `worker`) with pure domain validation in `domain`, repository/adapter traits + services in `app`, PostgreSQL SQLx repositories + Argon2id/JWT + `LocalFsStorageClient` + `StubVirusScanner` in `infra`, Axum REST endpoints/middleware + `utoipa` schemas in `api`, and React + TypeScript screens backed by the regenerated OpenAPI client in `frontend`.

**Tech Stack:** Rust 1.100+ (`axum`, `axum-extra` cookies/multipart, `argon2`, `jsonwebtoken`, `hmac`, `sha2`, `hex`, `rand`, `sqlx` 0.9, `utoipa`, `thiserror`, `uuid`, `chrono`), React + TypeScript + Vite (`react-hook-form`, `zod`, `@hookform/resolvers`, `@tanstack/react-query`, `react-router-dom`, `openapi-fetch`, Vitest, RTL, MSW), PostgreSQL 16.

**Spec:** `docs/superpowers/specs/2026-12-24-atrivona-admin-design.md` *(Prerequisite: Phase 0 merged to `main`, `docs/superpowers/plans/2026-12-24-phase-0-walking-skeleton-ci.md`)*

---

## Global Constraints

- **Prerequisite:** Execute Phase 1 only after Phase 0 is merged to `main` (Docker Desktop running with `postgres` and `redis` healthy).
- Strict TDD (`Red → Green → Refactor`) on every behavior; never skip, weaken, or delete tests.
- Never commit directly to `main`; each task targets a short-lived feature branch with Conventional Commits (`feat(...)`, `test(...)`, `chore(...)`).
- Zero `unwrap()` / `expect()` on runtime paths; all errors return `ErrorEnvelope { code, message, field_errors?, request_id }`.
- Zero `f64` / `f32` for money (even though Phase 1 has no money math, keep the rule intact).
- `crates/domain` stays pure (zero I/O, zero SQLx/Axum/Redis/Argon2/filesystem dependencies).
- Every mutating endpoint writes its `audit_logs` row **in the same PostgreSQL transaction** as the domain write.
- Fine-grained RBAC rules are explicitly deferred: `users.role` defaults to `admin` and `Authorizer` permits any active authenticated user while blocking unauthenticated (`401`) and inactive (`403`) users.
- OpenAPI drift forbidden: regenerate `docs/openapi.json` and `frontend/src/api/schema.d.ts` whenever API schemas change; run `cargo sqlx prepare --workspace` if compile-time `sqlx::query!` macros are introduced so `SQLX_OFFLINE=true` stays green in CI.
- Windows PowerShell note: prepend `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"` in terminal sessions where `%USERPROFILE%\.cargo\bin` is not inherited.

## Review Focus

1. **Stolen refresh token replay (token reuse):** Presenting an already-rotated or revoked refresh token must revoke the entire `family_id` and return HTTP `401` (`TOKEN_REUSED`) so both attacker and victim sessions are invalidated immediately. *(Pinned in Task 2, Step 4 & Task 5, Step 4)*
2. **Audit log atomicity & immutability:** A failing transaction must roll back both domain mutation and `audit_logs` insert (zero orphan audit rows), and `UPDATE`/`DELETE` on `audit_logs` must be rejected by PostgreSQL itself via trigger. *(Pinned in Task 1, Step 4 & Task 3, Step 3)*
3. **Spoofed extension, path traversal, oversized, or EICAR virus upload:** Uploading an executable renamed to `../../evil.pdf`, a `>10 MB` file, a `0`-byte file, or an `EICAR` test payload must be rejected before disk write, and valid uploads must store strictly under UUID keys inside `STORAGE_LOCAL_DIR`. *(Pinned in Task 1, Step 2 & Task 4, Step 3)*
4. **Tampered/expired signed download URL & inline XSS:** Modified `exp`/`sig` or expired download links must return `403`, and valid downloads must set `Content-Disposition: attachment` and `X-Content-Type-Options: nosniff`. *(Pinned in Task 4, Step 3 & Task 5, Step 4)*
5. **Frontend infinite `401` refresh loop & deactivated user lockout:** When `/api/v1/auth/refresh` returns `401`, the frontend client must stop retrying and redirect to `/login`; deactivating a user must revoke all their refresh tokens server-side in the same transaction. *(Pinned in Task 3, Step 3; Task 5, Step 4; Task 6, Step 2)*

---

## File Structure

| Path | Responsibility |
|---|---|
| `backend/crates/domain/src/{auth.rs,audit.rs,document.rs}` | Pure IDs, `Role`, `Actor`, `AuthError`, `NewAuditEntry`, `AllowedMime`, `validate_upload` |
| `backend/migrations/20261224000002_create_users_and_refresh_tokens.sql` | `users` and `refresh_tokens` tables with `family_id` and unique `token_hash` |
| `backend/migrations/20261224000003_create_audit_logs.sql` | `audit_logs` table + `BEFORE UPDATE OR DELETE` immutability trigger |
| `backend/migrations/20261224000004_create_documents.sql` | `documents` metadata table (UUID `storage_key`, SHA-256 checksum, uploader FK) |
| `backend/crates/app/src/{auth.rs,authorizer.rs,audit.rs,users.rs,documents.rs}` | Repository/adapter traits, `Authorizer` hook, `AuthService`, `AuditService`, `UserService`, `DocumentService` |
| `backend/crates/infra/src/{security.rs,storage.rs}` | Argon2id hasher, HS256 JWT issuer, SHA-256 token hasher, `LocalFsStorageClient`, `StubVirusScanner`, `HmacUrlSigner` |
| `backend/crates/infra/src/repos/{mod.rs,user_repo.rs,refresh_token_repo.rs,audit_repo.rs,user_uow.rs,document_repo.rs}` | SQLx repositories & transactional units of work |
| `backend/crates/infra/tests/{migrations_audit_immutability_test.rs,auth_repo_test.rs,audit_atomicity_test.rs,document_service_test.rs}` | Postgres + filesystem integration tests (`#[sqlx::test]`) |
| `backend/crates/api/src/bin/seed_admin.rs` | Local-only idempotent bootstrap `admin` user CLI |
| `backend/crates/api/src/{config.rs,error.rs,openapi.rs,main.rs}` | Extended `AppConfig`, error mapping (`401`/`403`/`404`/`409`/`413`/`422`/`429`/`500`), OpenAPI doc registration |
| `backend/crates/api/src/middleware/{mod.rs,auth.rs,rate_limit.rs}` | Dual cookie/Bearer JWT extractor loading active `Actor` + per-IP login rate limiter |
| `backend/crates/api/src/routes/{mod.rs,auth.rs,users.rs,audit.rs,documents.rs}` | REST controllers for auth, users, audit logs, and document upload/signed download |
| `backend/crates/api/tests/{auth_api_test.rs,users_audit_api_test.rs,documents_api_test.rs}` | End-to-end API integration tests via `tower::ServiceExt::oneshot` + real Postgres |
| `.env.example`, `docker-compose.yml` | Phase 1 env vars (`JWT_SECRET`, `DOWNLOAD_SIGNING_SECRET`, `STORAGE_LOCAL_DIR`, etc.) + `storage_data` volume |
| `docs/openapi.json`, `frontend/src/api/schema.d.ts` | Regenerated OpenAPI spec and TypeScript client types |
| `frontend/src/api/client.ts` | Cookie-enabled client + single-flight `401` refresh interceptor + typed auth/users/audit/document helpers |
| `frontend/src/auth/{AuthContext.tsx,ProtectedRoute.tsx}` | Session restore, login/logout state, and auth-gated route wrapper |
| `frontend/src/pages/{LoginPage.tsx,UsersPage.tsx}` | Login form (`react-hook-form` + `zod`) and Users CRUD/deactivate screen |
| `frontend/src/components/{AppShell.tsx,AuditDrawer.tsx,AttachmentUploader.tsx}` | Updated topbar (user badge, Audit Log button, Logout), slide-over audit drawer, attachment uploader |
| `frontend/src/{pages,components,auth}/*.test.tsx` | MSW-backed Vitest + RTL tests covering all UI flows and edge cases |

---

### Task 1: Domain Types (Auth, Audit, Document Validation) & Core PostgreSQL Migrations

**Branch:** `feat/phase-1-auth-audit-schema`

**Files:**
- Modify: `backend/crates/domain/Cargo.toml` (add `uuid` with `v4`/`serde`, `chrono` with `serde`, `thiserror`)
- Modify: `backend/crates/domain/src/lib.rs`
- Create: `backend/crates/domain/src/auth.rs`
- Create: `backend/crates/domain/src/audit.rs`
- Create: `backend/crates/domain/src/document.rs`
- Create: `backend/migrations/20261224000002_create_users_and_refresh_tokens.sql`
- Create: `backend/migrations/20261224000003_create_audit_logs.sql`
- Create: `backend/migrations/20261224000004_create_documents.sql`
- Test: `backend/crates/infra/tests/migrations_audit_immutability_test.rs`

**Interfaces:**
- Consumes: Phase 0 `domain` crate layout
- Produces:
  - `domain::auth::{UserId, Role, Actor, AuthError}` (`Role::Admin`, serde `snake_case`, `Display`/`FromStr`; `AuthError::{InvalidCredentials, InactiveUser, TokenExpired, TokenInvalid, TokenReused, Forbidden, RateLimited}`)
  - `domain::audit::{AuditChannel, NewAuditEntry, AuditValidationError}` (`AuditChannel::{Api, Email, Phone, InPerson, Worker, Scheduler}`; `NewAuditEntry::new(actor_id: Option<UserId>, actor_role: &str, module: &str, action: &str, entity_type: &str, entity_id: &str, channel: AuditChannel, proof_ref: Option<String>, metadata_json: serde_json::Value) -> Result<Self, AuditValidationError>`)
  - `domain::document::{DocumentId, AllowedMime, ValidatedUpload, DocumentValidationError, MAX_ATTACHMENT_BYTES}` (`MAX_ATTACHMENT_BYTES = 10 * 1024 * 1024`; `validate_upload(filename: &str, declared_mime: &str, bytes: &[u8]) -> Result<ValidatedUpload, DocumentValidationError>`)
  - Note: add `serde_json` to `domain/Cargo.toml` only for `metadata_json: serde_json::Value` (pure data, zero I/O).
  - SQL tables: `users`, `refresh_tokens`, `audit_logs` (+ immutability trigger), `documents`.

- [ ] **Step 1: Create branch and add pure domain dependencies**

Run: `git switch -c feat/phase-1-auth-audit-schema`
Add `uuid` (`v4`, `serde`), `chrono` (`serde`), `thiserror`, `serde_json` to `backend/crates/domain/Cargo.toml`.

- [ ] **Step 2: Write failing domain unit tests in `auth.rs`, `audit.rs`, and `document.rs` (pins Review Focus #3)**

Assert:
- `audit`: `new_audit_entry_requires_non_empty_module_action_entity`; `manual_channels_phone_and_in_person_require_non_empty_proof_ref` (both `None` and whitespace-only fail); `api_channel_accepts_optional_proof_ref`.
- `document`:
  - `accepts_valid_pdf_with_magic_bytes` (`b"%PDF-1.7..."`, `application/pdf`, `quote.pdf`)
  - `rejects_empty_file` (`0` bytes → `EmptyFile`)
  - `rejects_file_over_10mb` (`MAX_ATTACHMENT_BYTES + 1` → `FileTooLarge`)
  - `rejects_disallowed_extension_or_mime` (`malware.exe` → `UnsupportedType`)
  - `rejects_spoofed_pdf_magic_bytes` (`b"MZ\x90\x00"` declared as `application/pdf` filename `../../evil.pdf` → `ContentMismatch`)
  - `sanitizes_path_traversal_display_name` (valid PDF bytes named `../../folder\\doc.pdf` stores `original_filename == "doc.pdf"` with no `/`, `\`, or `..`)
  - `accepts_png_jpeg_docx_xlsx_and_utf8_csv_magic_checks`

Run: `cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: FAIL (modules not implemented).

- [ ] **Step 3: Implement `domain::auth`, `domain::audit`, and `domain::document`, then verify pass**

Magic byte rules: PDF `%PDF-`, PNG `\x89PNG\r\n\x1a\n`, JPEG `\xFF\xD8\xFF`, DOCX/XLSX `PK\x03\x04`, CSV valid UTF-8 with no NUL bytes. Strip directory prefixes (`/` and `\`) when computing `ValidatedUpload.original_filename`.
Run: `cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: PASS.

- [ ] **Step 4: Write failing Postgres migration immutability test (pins Review Focus #2)**

Create `backend/crates/infra/tests/migrations_audit_immutability_test.rs` using `#[sqlx::test(migrations = "../../migrations")]`:
- `audit_logs_rejects_update_and_delete`: inserts one valid row into `audit_logs`, runs `UPDATE audit_logs SET action = 'tampered' WHERE id = $1` (assert `is_err()`), runs `DELETE FROM audit_logs WHERE id = $1` (assert `is_err()`), then confirms the original `action` is unchanged.
- `users_email_unique_case_insensitive`: inserts `Admin@Atrivona.Local` and asserts inserting `admin@atrivona.local` fails with a unique constraint error.

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test migrations_audit_immutability_test`
Expected: FAIL (tables do not exist yet).

- [ ] **Step 5: Write migrations `20261224000002`–`20261224000004`**

- `20261224000002_create_users_and_refresh_tokens.sql`:
  - `users`: `id UUID PRIMARY KEY`, `email TEXT NOT NULL`, `name TEXT NOT NULL`, `password_hash TEXT NOT NULL`, `role TEXT NOT NULL DEFAULT 'admin'`, `is_active BOOLEAN NOT NULL DEFAULT TRUE`, `created_at TIMESTAMPTZ NOT NULL DEFAULT now()`, `updated_at TIMESTAMPTZ NOT NULL DEFAULT now()`, plus `CREATE UNIQUE INDEX users_email_lower_idx ON users (lower(email));`.
  - `refresh_tokens`: `id UUID PRIMARY KEY`, `user_id UUID NOT NULL REFERENCES users(id)`, `family_id UUID NOT NULL`, `token_hash CHAR(64) NOT NULL UNIQUE`, `expires_at TIMESTAMPTZ NOT NULL`, `revoked_at TIMESTAMPTZ`, `replaced_by_id UUID REFERENCES refresh_tokens(id)`, `created_at TIMESTAMPTZ NOT NULL DEFAULT now()`, plus indexes on `user_id` and `family_id`.
- `20261224000003_create_audit_logs.sql`:
  - `audit_logs`: `id UUID PRIMARY KEY`, `actor_id UUID REFERENCES users(id)`, `actor_role TEXT NOT NULL`, `occurred_at TIMESTAMPTZ NOT NULL DEFAULT now()`, `module TEXT NOT NULL`, `action TEXT NOT NULL`, `entity_type TEXT NOT NULL`, `entity_id TEXT NOT NULL`, `channel TEXT NOT NULL`, `proof_ref TEXT`, `metadata_json JSONB NOT NULL DEFAULT '{}'::jsonb`.
  - Indexes on `occurred_at DESC`, `(entity_type, entity_id)`, `actor_id`, `module`.
  - Function `prevent_audit_log_mutation()` raising `EXCEPTION 'audit_logs is immutable'` attached as `BEFORE UPDATE OR DELETE ON audit_logs FOR EACH ROW`.
- `20261224000004_create_documents.sql`:
  - `documents`: `id UUID PRIMARY KEY`, `storage_key UUID NOT NULL UNIQUE`, `original_filename TEXT NOT NULL`, `mime_type TEXT NOT NULL`, `size_bytes BIGINT NOT NULL CHECK (size_bytes > 0 AND size_bytes <= 10485760)`, `sha256_hex CHAR(64) NOT NULL`, `uploaded_by UUID NOT NULL REFERENCES users(id)`, `created_at TIMESTAMPTZ NOT NULL DEFAULT now()`.

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test migrations_audit_immutability_test`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add -- backend/crates/domain/ backend/migrations/ backend/crates/infra/tests/migrations_audit_immutability_test.rs
git commit -m "feat(auth,audit,docs): add domain validation types and core migrations"
```

---

### Task 2: AuthService, Argon2id, JWT/Rotating Refresh Tokens & Seed Admin CLI

**Branch:** `feat/phase-1-auth-service`

**Files:**
- Modify: `backend/Cargo.toml` (workspace deps: `argon2`, `jsonwebtoken`, `sha2`, `hex`, `rand`, `chrono`, `uuid`)
- Modify: `backend/crates/app/src/lib.rs`
- Create: `backend/crates/app/src/auth.rs`
- Modify: `backend/crates/infra/src/lib.rs`
- Create: `backend/crates/infra/src/security.rs`
- Create: `backend/crates/infra/src/repos/mod.rs`, `user_repo.rs`, `refresh_token_repo.rs`
- Test: `backend/crates/infra/tests/auth_repo_test.rs`
- Create: `backend/crates/api/src/bin/seed_admin.rs`

**Interfaces:**
- Consumes: `domain::auth::{UserId, Role, Actor, AuthError}` (Task 1)
- Produces:
  - `app::auth::{UserRecord, UserProfile, AuthTokens, RefreshTokenRecord, PasswordHasher, TokenIssuer, UserRepo, RefreshTokenRepo, AuthService}`
    - `AuthService::login(&self, email: &str, password: &str) -> Result<(UserProfile, AuthTokens), AuthError>`
    - `AuthService::refresh(&self, raw_refresh_token: &str) -> Result<(UserProfile, AuthTokens), AuthError>`
    - `AuthService::logout(&self, raw_refresh_token: &str) -> Result<(), AuthError>`
    - `AuthService::me(&self, user_id: UserId) -> Result<UserProfile, AuthError>`
  - `infra::security::{Argon2PasswordHasher, JwtTokenIssuer, hash_refresh_token(raw: &str) -> String, generate_refresh_token() -> String}`
  - `infra::repos::{PgUserRepo, PgRefreshTokenRepo}`
  - Binary `seed-admin` (exits non-zero if `APP_ENV != "local"` or required env vars missing; idempotent on `lower(email)`)

- [ ] **Step 1: Create branch and write failing unit tests in `backend/crates/app/src/auth.rs` (pins Review Focus #1)**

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

- [ ] **Step 2: Implement `app::auth` service and traits, verify `app` tests pass**

Run: `cargo test --manifest-path backend/Cargo.toml -p app`
Expected: PASS.

- [ ] **Step 3: Write failing tests for `Argon2PasswordHasher`, `JwtTokenIssuer` (`infra/src/security.rs`) and `PgUserRepo` / `PgRefreshTokenRepo` (`infra/tests/auth_repo_test.rs`)**

Assert:
- `argon2_hash_verifies_correct_password_and_rejects_wrong`
- `jwt_roundtrip_preserves_claims_and_rejects_expired_or_tampered_secret`
- `pg_refresh_token_rotate_atomically_revokes_old_and_inserts_new`
- `pg_refresh_token_revoke_family_marks_all_tokens_in_family_revoked`
- `pg_refresh_token_revoke_all_for_user_revokes_every_family`

Run: `cargo test --manifest-path backend/Cargo.toml -p infra`
Expected: FAIL.

- [ ] **Step 4: Implement `infra::security`, `PgUserRepo`, `PgRefreshTokenRepo`, and `backend/crates/api/src/bin/seed_admin.rs`**

`seed_admin.rs` reads `APP_ENV`, `DATABASE_URL`, `SEED_ADMIN_EMAIL`, `SEED_ADMIN_PASSWORD`, `SEED_ADMIN_NAME`; refuses to run unless `APP_ENV == "local"`; hashes password via `Argon2PasswordHasher`; inserts active `admin` user if email does not already exist (logs whether created or already present; never prints the password).
Run: `cargo test --manifest-path backend/Cargo.toml -p infra`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add -- backend/Cargo.toml backend/Cargo.lock backend/crates/app/ backend/crates/infra/ backend/crates/api/src/bin/seed_admin.rs
git commit -m "feat(auth): add AuthService, Argon2id, JWT rotation, and seed-admin CLI"
```

---

### Task 3: Transactional AuditService, UserService & Central Authorizer Hook

**Branch:** `feat/phase-1-users-audit-authorizer`

**Files:**
- Modify: `backend/crates/app/src/lib.rs`
- Create: `backend/crates/app/src/authorizer.rs`
- Create: `backend/crates/app/src/audit.rs`
- Create: `backend/crates/app/src/users.rs`
- Modify: `backend/crates/infra/src/repos/mod.rs`
- Create: `backend/crates/infra/src/repos/audit_repo.rs`
- Create: `backend/crates/infra/src/repos/user_uow.rs`
- Test: `backend/crates/infra/tests/audit_atomicity_test.rs`

**Interfaces:**
- Consumes: `domain::{auth, audit}`, `app::auth::{UserProfile, PasswordHasher}` (Tasks 1–2)
- Produces:
  - `app::authorizer::{Action, Authorizer, AuthenticatedActiveAuthorizer}` (`Action::{UsersRead, UsersWrite, AuditRead, DocumentsUpload, DocumentsDownload}`)
  - `app::audit::{AuditFilter, AuditLogRecord, AuditLogPage, AuditRepo, AuditService}`
  - `app::users::{CreateUserInput, UpdateUserInput, UserError, UserUnitOfWork, UserService}`
    - `UserService::list(&self, actor: &Actor) -> Result<Vec<UserProfile>, UserError>`
    - `UserService::create(&self, actor: &Actor, input: CreateUserInput) -> Result<UserProfile, UserError>`
    - `UserService::update(&self, actor: &Actor, id: UserId, input: UpdateUserInput) -> Result<UserProfile, UserError>`
  - `infra::repos::{PgAuditRepo, PgUserUnitOfWork}`

- [ ] **Step 1: Write failing unit tests for `Authorizer`, `AuditService`, and `UserService`**

Assert:
- `authenticated_active_authorizer_allows_all_phase_1_actions`
- `user_service_propagates_authorizer_forbidden_without_touching_uow` (using a `DenyAllAuthorizer` stub — proves the central policy hook runs on every call!)
- `user_service_validates_non_empty_name_email_and_password_min_length_8`

Run: `cargo test --manifest-path backend/Cargo.toml -p app`
Expected: FAIL.

- [ ] **Step 2: Implement `authorizer.rs`, `audit.rs`, and `users.rs`, verify pass**

Run: `cargo test --manifest-path backend/Cargo.toml -p app`
Expected: PASS.

- [ ] **Step 3: Write failing `#[sqlx::test]` atomicity & deactivation-lockout tests (pins Review Focus #2 & #5)**

Create `backend/crates/infra/tests/audit_atomicity_test.rs`:
- `create_user_writes_user_and_audit_log_in_same_tx`: asserts user exists and `audit_logs` has 1 row (`module="users"`, `action="user_created"`, `actor_id`, `entity_id`).
- `duplicate_email_rolls_back_without_orphan_audit_log`: calls `create` with existing email, asserts `Conflict` error and `COUNT(*) FROM audit_logs` did not increase.
- `deactivating_user_revokes_all_refresh_tokens_atomically`: inserts active user + 2 refresh tokens, calls `update(id, is_active: Some(false))`, asserts both tokens now have `revoked_at IS NOT NULL` and an `user_updated` audit log row exists.
- `audit_repo_filters_by_module_entity_actor_and_paginates`.

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test audit_atomicity_test`
Expected: FAIL.

- [ ] **Step 4: Implement `PgAuditRepo` and `PgUserUnitOfWork`, verify pass**

Inside `PgUserUnitOfWork`, open one `sqlx::Transaction`, perform user write + optional `UPDATE refresh_tokens SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL` (when deactivating) + `insert_audit_log(&mut tx, entry)`, and commit.
Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test audit_atomicity_test`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add -- backend/crates/app/ backend/crates/infra/
git commit -m "feat(audit,users): add central Authorizer hook and transactional UserService"
```

---

### Task 4: DocumentService, LocalFsStorageClient, StubVirusScanner & HMAC Signed URLs

**Branch:** `feat/phase-1-documents-storage`

**Files:**
- Modify: `backend/Cargo.toml` (add `hmac`)
- Modify: `backend/crates/app/src/lib.rs`
- Create: `backend/crates/app/src/documents.rs`
- Modify: `backend/crates/infra/src/lib.rs`
- Create: `backend/crates/infra/src/storage.rs`
- Modify: `backend/crates/infra/src/repos/mod.rs`
- Create: `backend/crates/infra/src/repos/document_repo.rs`
- Test: `backend/crates/infra/tests/document_service_test.rs`

**Interfaces:**
- Consumes: `domain::document::{DocumentId, ValidatedUpload, DocumentValidationError, validate_upload}`, `app::authorizer::{Authorizer, Action}` (Tasks 1 & 3)
- Produces:
  - `app::documents::{DocumentMeta, SignedDownloadUrl, DocumentError, StorageClient, VirusScanner, UrlSigner, DocumentRepo, DocumentService}`
    - `DocumentService::upload(&self, actor: &Actor, filename: &str, declared_mime: &str, bytes: &[u8]) -> Result<DocumentMeta, DocumentError>`
    - `DocumentService::create_signed_download(&self, actor: &Actor, doc_id: DocumentId) -> Result<SignedDownloadUrl, DocumentError>`
    - `DocumentService::download_verified(&self, doc_id: DocumentId, expires_at: i64, signature_hex: &str) -> Result<(DocumentMeta, Vec<u8>), DocumentError>`
  - `infra::storage::{LocalFsStorageClient, StubVirusScanner, HmacUrlSigner}`
  - `infra::repos::PgDocumentRepo`

- [ ] **Step 1: Write failing unit tests for `LocalFsStorageClient`, `StubVirusScanner`, and `HmacUrlSigner` (pins Review Focus #3 & #4)**

Assert:
- `local_fs_rejects_non_uuid_storage_key` (`"../etc/passwd"` → error)
- `local_fs_put_get_delete_roundtrip_in_tempdir`
- `stub_virus_scanner_rejects_eicar_filename_and_payload` (`"EICAR-STANDARD-ANTIVIRUS-TEST-FILE"`)
- `hmac_signer_accepts_valid_signature_and_rejects_tampered_or_expired`

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --lib`
Expected: FAIL.

- [ ] **Step 2: Implement `infra::storage` and verify pass**

`LocalFsStorageClient::put(key, bytes)` enforces `Uuid::parse_str(key)` and writes atomically (temp file + rename inside `base_dir`). `HmacUrlSigner` signs `"{doc_id}:{expires_at}"` using HMAC-SHA256 and verifies with `Mac::verify_slice` (constant-time).
Run: `cargo test --manifest-path backend/Cargo.toml -p infra --lib`
Expected: PASS.

- [ ] **Step 3: Write failing `#[sqlx::test]` integration tests (`infra/tests/document_service_test.rs`)**

Assert:
- `upload_pdf_stores_under_uuid_key_creates_doc_and_audit_row` (verifies path-traversal filename `../../quote.pdf` saves sanitized `original_filename="quote.pdf"` and file on disk is strictly named `<storage_key>` inside `tempdir`)
- `upload_eicar_is_rejected_with_no_file_on_disk_and_no_db_row`
- `signed_download_returns_bytes_for_valid_url_and_rejects_tampered_or_expired`
- `upload_cleans_up_blob_when_db_insert_fails` (using non-existent `actor_id` FK violation)

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test document_service_test`
Expected: FAIL.

- [ ] **Step 4: Implement `app::documents` and `PgDocumentRepo`, verify pass**

Run: `cargo test --manifest-path backend/Cargo.toml -p app -p infra`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add -- backend/Cargo.toml backend/Cargo.lock backend/crates/app/ backend/crates/infra/
git commit -m "feat(docs): add DocumentService, local storage stub, virus scan hook, and HMAC signing"
```

---

### Task 5: Auth, Users, Audit & Documents REST API, Login Rate Limiter & OpenAPI Export

**Branch:** `feat/phase-1-api-endpoints`

**Files:**
- Modify: `backend/crates/api/Cargo.toml` (add `axum-extra` with `cookie` and `multipart`, `axum` `multipart` feature if used)
- Modify: `backend/crates/api/src/{lib.rs,config.rs,error.rs,openapi.rs,main.rs}`
- Replace `backend/crates/api/src/routes.rs` with `backend/crates/api/src/routes/{mod.rs,auth.rs,users.rs,audit.rs,documents.rs}`
- Create: `backend/crates/api/src/middleware/{mod.rs,auth.rs,rate_limit.rs}`
- Modify: `.env.example`, `docker-compose.yml`
- Test: `backend/crates/api/tests/{auth_api_test.rs,users_audit_api_test.rs,documents_api_test.rs}`
- Regenerate: `docs/openapi.json`

**Interfaces:**
- Consumes: Services/repos from Tasks 2–4, Phase 0 `build_router` health route & `ErrorEnvelope`
- Produces:
  - Extended `AppConfig` keys: `JWT_SECRET`, `JWT_ACCESS_TTL_SECS` (default `900`), `REFRESH_TOKEN_TTL_SECS` (default `604800`), `COOKIE_SECURE` (default `false`), `STORAGE_LOCAL_DIR` (default `./data/storage`), `DOWNLOAD_SIGNING_SECRET`, `DOWNLOAD_URL_TTL_SECS` (default `300`), `LOGIN_RATE_LIMIT_PER_MIN` (default `10`).
  - Cookies: `atrivona_access` & `atrivona_refresh` (`HttpOnly`, `SameSite=Lax`, `Path=/api/v1`, optional `Secure`).
  - Middleware: `AuthUser` extractor checking `Authorization: Bearer <jwt>` first, then `atrivona_access` cookie, then verifying user is still `is_active = true` in Postgres.
  - Endpoints:
    - Public: `GET /api/v1/health`, `GET /api/v1/openapi.json`, `POST /api/v1/auth/login` (rate-limited), `POST /api/v1/auth/refresh`, `POST /api/v1/auth/logout`, `GET /api/v1/documents/{id}/download?exp=<unix>&sig=<hex>` (HMAC-authorized)
    - Protected (`AuthUser` + `Authorizer`): `GET /api/v1/auth/me`, `GET /api/v1/users`, `POST /api/v1/users`, `PATCH /api/v1/users/{id}`, `GET /api/v1/audit-logs`, `POST /api/v1/documents` (multipart `file`), `POST /api/v1/documents/{id}/download-url`
  - Response headers on `GET /api/v1/documents/{id}/download`: `Content-Type: <mime>`, `Content-Disposition: attachment; filename="<sanitized>"`, `X-Content-Type-Options: nosniff`.
  - Error status mapping: `401` (`UNAUTHENTICATED` / `INVALID_CREDENTIALS` / `TOKEN_INVALID` / `TOKEN_EXPIRED` / `TOKEN_REUSED`), `403` (`FORBIDDEN` / `INACTIVE_USER` / `INVALID_SIGNATURE`), `404` (`NOT_FOUND`), `409` (`CONFLICT`), `413` (`FILE_TOO_LARGE`), `422` (`VALIDATION_ERROR` / `INFECTED_FILE`), `429` (`RATE_LIMITED`), `500` (`INTERNAL_ERROR`).

- [ ] **Step 1: Extend `AppConfig` (+ unit tests), `.env.example`, and `docker-compose.yml`**

Add `storage_data:/app/data/storage` volume and Phase 1 local dev env vars to `docker-compose.yml` (`api` service) and `.env.example` (never commit real prod secrets; use clearly marked `_local_dev_only_` strings in `.env.example`). Ensure `AppConfig::from_env_map` rejects missing `JWT_SECRET` or `DOWNLOAD_SIGNING_SECRET` with explicit var names.

- [ ] **Step 2: Write failing API integration tests (`auth_api_test.rs`, `users_audit_api_test.rs`, `documents_api_test.rs`) (pins Review Focus #1, #4, #5)**

Using `#[sqlx::test(migrations = "../../migrations")]` + `tower::ServiceExt::oneshot`:
- `auth_api_test.rs`: `login_sets_httponly_cookies_and_returns_user`; `me_accepts_cookie_and_bearer_header_and_rejects_missing_with_401`; `refresh_rotates_cookies_and_reuse_returns_401_token_reused`; `logout_clears_cookies_and_revokes_token`; `login_exceeding_rate_limit_returns_429`.
- `users_audit_api_test.rs`: `unauthenticated_users_and_audit_return_401`; `create_and_update_user_emits_audit_log_entries`; `deactivated_user_cannot_call_me_or_refresh`; `denying_authorizer_returns_403_json_error_envelope`.
- `documents_api_test.rs`: `upload_pdf_and_download_via_signed_url_sets_nosniff_and_attachment`; `eicar_upload_returns_422`; `oversized_upload_returns_413`; `tampered_or_expired_signature_returns_403`.

Run: `cargo test --manifest-path backend/Cargo.toml -p api --tests`
Expected: FAIL.

- [ ] **Step 3: Implement middleware (`auth.rs`, `rate_limit.rs`), routes (`auth.rs`, `users.rs`, `audit.rs`, `documents.rs`), `error.rs`, `openapi.rs`, and wire `main.rs`**

Ensure `DefaultBodyLimit::max(MAX_ATTACHMENT_BYTES + 1024 * 1024)` (or explicit multipart read cap) allows returning clean JSON `413` `FILE_TOO_LARGE` when a file exceeds 10 MB. Rate limiter uses a lightweight Tokio-safe `Arc<Mutex<HashMap<IpAddr, VecDeque<Instant>>>>` sliding 60-second window (zero extra crate needed). Keep Phase 0's `build_router(health_service)` helper (or introduce `build_app_router(state)`) so all Phase 0 `health_test.rs` tests keep passing unchanged!

- [ ] **Step 4: Run full backend checks & regenerate `docs/openapi.json`**

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo fmt --manifest-path backend/Cargo.toml --all -- --check
cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --manifest-path backend/Cargo.toml --workspace
cargo run --manifest-path backend/Cargo.toml --bin export-openapi -- docs/openapi.json
```
Expected: All exit `0`; `docs/openapi.json` contains all Phase 1 endpoints and schemas.

- [ ] **Step 5: Commit**

```bash
git add -- backend/ .env.example docker-compose.yml docs/openapi.json
git commit -m "feat(api): add auth, users, audit, and document endpoints with rate limiting"
```

---

### Task 6: Frontend Login, Session Refresh, Users Admin, Audit Log Drawer & Attachment Uploader

**Branch:** `feat/phase-1-frontend-auth-audit`

**Files:**
- Modify: `frontend/package.json`, `frontend/package-lock.json` (add `react-hook-form`, `zod`, `@hookform/resolvers`)
- Regenerate: `frontend/src/api/schema.d.ts`
- Modify: `frontend/src/api/client.ts`, `frontend/src/components/AppShell.tsx`, `frontend/src/App.tsx`
- Create: `frontend/src/auth/AuthContext.tsx`, `frontend/src/auth/ProtectedRoute.tsx`
- Create: `frontend/src/pages/LoginPage.tsx`, `frontend/src/pages/UsersPage.tsx`
- Create: `frontend/src/components/AuditDrawer.tsx`, `frontend/src/components/AttachmentUploader.tsx`
- Test: `frontend/src/auth/AuthRefresh.test.tsx`, `frontend/src/pages/LoginPage.test.tsx`, `frontend/src/pages/UsersPage.test.tsx`, `frontend/src/components/AuditDrawer.test.tsx`, `frontend/src/components/AttachmentUploader.test.tsx` (and update `AppShell.test.tsx` for auth topbar)

**Interfaces:**
- Consumes: Regenerated `docs/openapi.json` (Task 5)
- Produces:
  - `apiClient` configured with `credentials: 'include'` and single-flight `401` refresh middleware (`POST /api/v1/auth/refresh` retried at most once; never triggers on `/auth/login`, `/auth/refresh`, `/auth/logout`, or `/health`)
  - `AuthProvider` / `useAuth()` (`user`, `isLoading`, `login`, `logout`)
  - `ProtectedRoute` redirecting unauthenticated users to `/login`
  - `UsersPage` wired to `/admin` (create user modal, edit name/role, activate/deactivate toggle)
  - `AuditDrawer` slide-over panel opened from topbar `Audit Log` button (filter by module + load more pagination)
  - `AttachmentUploader` reusable component (`{ onUploaded: (doc: DocumentMeta) => void; disabled?: boolean }`) ready for Phase 3+ manual-entry proof uploads

- [ ] **Step 1: Install form/validation deps and regenerate `frontend/src/api/schema.d.ts`**

Run:
```powershell
npm --prefix frontend install react-hook-form zod @hookform/resolvers
npm --prefix frontend run api:gen
```
Expected: `frontend/src/api/schema.d.ts` contains `/api/v1/auth/login`, `/api/v1/users`, `/api/v1/audit-logs`, `/api/v1/documents`.

- [ ] **Step 2: Write failing MSW tests (pins Review Focus #5)**

- `AuthRefresh.test.tsx`: `retries_once_after_single_flight_refresh_on_401` (2 concurrent `401` calls trigger only **1** `POST /api/v1/auth/refresh` and both succeed on retry); `stops_and_logs_out_when_refresh_returns_401` (no infinite loop; `/auth/refresh` called exactly once).
- `LoginPage.test.tsx`: validates empty/invalid email via Zod; submits valid credentials → navigates to `/`; shows inline error on `401`.
- `UsersPage.test.tsx`: renders users list; creates user via modal; toggles active status to deactivated.
- `AuditDrawer.test.tsx`: opens on button click, lists audit entries, filters by module (`users`).
- `AttachmentUploader.test.tsx`: rejects `.exe` and `>10 MB` client-side before `fetch`; uploads valid `.pdf` and invokes `onUploaded`; fetches signed download URL.

Run: `npm --prefix frontend run test -- --run`
Expected: FAIL.

- [ ] **Step 3: Implement `client.ts` refresh middleware, `AuthContext`, `ProtectedRoute`, `LoginPage`, `UsersPage`, `AuditDrawer`, `AttachmentUploader`, and wire `AppShell` + `App.tsx`**

Match existing `tokens.css` variables and accessible labels (`aria-label`, `<label htmlFor>`). Update `AppShell.test.tsx` to wrap in a mocked `AuthProvider`.

- [ ] **Step 4: Run full local CI parity verification**

Run: `powershell -ExecutionPolicy Bypass -File scripts/verify-ci-local.ps1`
Expected: exits `0` — backend `fmt`/`clippy`/`test`/`SQLX_OFFLINE=true check`, OpenAPI drift check, and frontend `lint`/`typecheck`/`test`/`build` all pass.

- [ ] **Step 5: Commit**

```bash
git add -- frontend/
git commit -m "feat(frontend): add login, session refresh, users admin, audit drawer, and attachment uploader"
```
