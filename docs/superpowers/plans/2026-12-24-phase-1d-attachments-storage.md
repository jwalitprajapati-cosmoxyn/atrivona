# Phase 1D — Validated Attachments & Signed Downloads Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver validated file attachments (`pdf`, `png`, `jpg`/`jpeg`, `csv`, `xlsx`, `docx`, max `10 MB`, magic-byte check, path-traversal sanitization, `StubVirusScanner`), UUID-keyed `LocalFsStorageClient`, HMAC-SHA256 signed download URLs (`Content-Disposition: attachment`, `X-Content-Type-Options: nosniff`), and the reusable `AttachmentUploader` React component ready for Phase 3+ manual-entry proof uploads.

**Architecture:** Adds pure validation in `domain::document`, adapter traits & `DocumentService` in `app::documents`, local filesystem storage + stub virus scanner + HMAC URL signer + SQLx repo in `infra`, multipart upload & signed download routes in `api`, and `AttachmentUploader` in `frontend`.

**Tech Stack:** Rust 1.100+ (`hmac`, `sha2`, `hex`, `sqlx` 0.9, `axum` + `axum-extra` multipart, `utoipa`, `thiserror`, `uuid`, `chrono`), React + TypeScript (`@tanstack/react-query`, `openapi-fetch`, Vitest, RTL, MSW), PostgreSQL 16.

**Spec:** `docs/superpowers/specs/2026-12-24-atrivona-admin-design.md` | **Rollup Index:** `docs/superpowers/plans/2026-12-24-phase-1-auth-audit-attachments.md` *(Prerequisite: Phase 1C merged to `main`)*

---

## Global Constraints

- **Prerequisite:** Execute only after Phase 1C is merged to `main` (reuses `AuthUser` from 1A, `Authorizer` & `insert_audit_log_tx` from 1B).
- Strict TDD (`Red → Green → Refactor`); never skip, weaken, or delete tests.
- Never commit directly to `main` and never merge into `main` locally; use short-lived feature branches with Conventional Commits. **Ask explicit user permission before every `git commit`** (show branch, changed files, proposed message). Push, open the PR, and squash-merge **exclusively on GitHub**; sync local `main` with `git switch main && git pull --ff-only origin main`.
- Zero `unwrap()` / `expect()` on runtime paths; uniform `ErrorEnvelope` responses.
- Never trust client-supplied filenames on disk; storage keys are strictly UUIDs inside `STORAGE_LOCAL_DIR`.
- OpenAPI drift forbidden: regenerate `docs/openapi.json` and `frontend/src/api/schema.d.ts`.

## Review Focus

1. **Spoofed extension, path traversal, oversized, empty, or EICAR upload:** Executable bytes renamed to `../../evil.pdf`, `0`-byte files, `>10 MB` files, and `EICAR` payloads must be rejected before writing to disk; valid uploads sanitize display names and store under UUID keys strictly inside `STORAGE_LOCAL_DIR`. *(Pinned in Task 1, Step 2; Task 2, Step 3; Task 3, Step 2)*
2. **Orphan blob on DB failure:** If metadata/audit transaction fails after writing to `LocalFsStorageClient`, the newly written blob must be deleted immediately. *(Pinned in Task 2, Step 3)*
3. **Tampered/expired signed download URL & inline XSS:** Altered `exp`/`sig` or expired URLs must return HTTP `403`, and valid downloads must include `Content-Disposition: attachment` and `X-Content-Type-Options: nosniff`. *(Pinned in Task 2, Step 1 & Task 3, Step 2)*

---

## File Structure

| Path | Responsibility |
|---|---|
| `backend/crates/domain/src/document.rs` | `DocumentId`, `MAX_ATTACHMENT_BYTES`, `AllowedMime`, `ValidatedUpload`, `validate_upload` |
| `backend/migrations/20261224000004_create_documents.sql` | `documents` metadata table (`storage_key UUID UNIQUE`, size CHECK, SHA-256) |
| `backend/crates/app/src/documents.rs` | `StorageClient`, `VirusScanner`, `UrlSigner`, `DocumentRepo`, `DocumentService` |
| `backend/crates/infra/src/{storage.rs,repos/document_repo.rs}` | `LocalFsStorageClient`, `StubVirusScanner`, `HmacUrlSigner`, `PgDocumentRepo` |
| `backend/crates/infra/tests/document_service_test.rs` | `#[sqlx::test]` + tempdir integration tests |
| `backend/crates/api/src/{config.rs,error.rs,openapi.rs,main.rs}` | Storage/signing env config, `413`/`422`/`403` mappings, OpenAPI registration |
| `backend/crates/api/src/routes/documents.rs` | `POST /api/v1/documents`, `POST /api/v1/documents/{id}/download-url`, `GET /api/v1/documents/{id}/download` |
| `backend/crates/api/tests/documents_api_test.rs` | Multipart upload, EICAR, `413`, signed download header & tamper tests |
| `.env.example`, `docker-compose.yml` | `STORAGE_LOCAL_DIR`, `DOWNLOAD_SIGNING_SECRET`, `DOWNLOAD_URL_TTL_SECS`, `storage_data` volume |
| `docs/openapi.json`, `frontend/src/api/schema.d.ts` | Regenerated OpenAPI spec & TS types |
| `frontend/src/components/AttachmentUploader.tsx`, `AttachmentUploader.test.tsx` | Reusable upload + signed download component ready for Phase 3+ |

---

### Task 1: `domain::document` Validation & `documents` Migration

**Branch:** `feat/phase-1d-documents-schema`

**Files:**
- Modify: `backend/crates/domain/src/lib.rs`
- Create: `backend/crates/domain/src/document.rs`
- Create: `backend/migrations/20261224000004_create_documents.sql`

**Interfaces:**
- Consumes: Phase 1A `users(id)` FK
- Produces:
  - `domain::document::{DocumentId(pub Uuid), MAX_ATTACHMENT_BYTES, AllowedMime, ValidatedUpload, DocumentValidationError, validate_upload}`
    - `MAX_ATTACHMENT_BYTES: usize = 10 * 1024 * 1024`
    - `AllowedMime::{Pdf, Png, Jpeg, Csv, Xlsx, Docx}`
    - `validate_upload(filename: &str, declared_mime: &str, bytes: &[u8]) -> Result<ValidatedUpload, DocumentValidationError>`
  - Table: `documents`

- [ ] **Step 1: Create branch and write failing domain tests in `document.rs` (pins Review Focus #1)**

Run: `git switch -c feat/phase-1d-documents-schema`
Assert:
- `accepts_valid_pdf_with_magic_bytes` (`b"%PDF-1.7..."`)
- `rejects_empty_file` (`0` bytes → `EmptyFile`)
- `rejects_file_over_10mb` (`MAX_ATTACHMENT_BYTES + 1` → `FileTooLarge`)
- `rejects_disallowed_extension_or_mime` (`malware.exe` → `UnsupportedType`)
- `rejects_spoofed_pdf_magic_bytes` (`b"MZ\x90\x00"` as `../../evil.pdf` → `ContentMismatch`)
- `sanitizes_path_traversal_display_name` (`../../folder\\doc.pdf` → `original_filename == "doc.pdf"`)
- `accepts_png_jpeg_docx_xlsx_and_utf8_csv_magic_checks`

Run: `cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: FAIL.

- [ ] **Step 2: Implement `domain::document` and create `20261224000004_create_documents.sql`**

Magic bytes: PDF `%PDF-`, PNG `\x89PNG\r\n\x1a\n`, JPEG `\xFF\xD8\xFF`, DOCX/XLSX `PK\x03\x04`, CSV valid UTF-8 without NUL bytes. Strip directory prefixes (`/` and `\`). Migration defines `documents` (`id UUID PRIMARY KEY`, `storage_key UUID NOT NULL UNIQUE`, `original_filename TEXT NOT NULL`, `mime_type TEXT NOT NULL`, `size_bytes BIGINT NOT NULL CHECK (size_bytes > 0 AND size_bytes <= 10485760)`, `sha256_hex CHAR(64) NOT NULL`, `uploaded_by UUID NOT NULL REFERENCES users(id)`, `created_at TIMESTAMPTZ NOT NULL DEFAULT now()`).

Run: `cargo test --manifest-path backend/Cargo.toml -p domain`
Expected: PASS.

- [ ] **Step 3: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/crates/domain/ backend/migrations/20261224000004_create_documents.sql
git commit -m "feat(docs): add document upload validation and documents migration"
git push -u origin feat/phase-1d-documents-schema
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.

---

### Task 2: `DocumentService`, `LocalFsStorageClient`, `StubVirusScanner` & `HmacUrlSigner`

**Branch:** `feat/phase-1d-documents-service`

**Files:**
- Modify: `backend/Cargo.toml` (add `hmac` workspace dep)
- Modify: `backend/crates/app/src/lib.rs`
- Create: `backend/crates/app/src/documents.rs`
- Modify: `backend/crates/infra/src/lib.rs`
- Create: `backend/crates/infra/src/storage.rs`
- Modify: `backend/crates/infra/src/repos/mod.rs`
- Create: `backend/crates/infra/src/repos/document_repo.rs`
- Test: `backend/crates/infra/tests/document_service_test.rs`

**Interfaces:**
- Consumes: `domain::document::*` (Task 1), `app::authorizer::{Authorizer, Action}` & `infra::repos::audit_repo::insert_audit_log_tx` (Phase 1B)
- Produces:
  - `app::documents::{DocumentMeta, SignedDownloadUrl, DocumentError, StorageClient, VirusScanner, UrlSigner, DocumentRepo, DocumentService}`
    - `upload(&self, actor: &Actor, filename: &str, declared_mime: &str, bytes: &[u8]) -> Result<DocumentMeta, DocumentError>`
    - `create_signed_download(&self, actor: &Actor, doc_id: DocumentId) -> Result<SignedDownloadUrl, DocumentError>`
    - `download_verified(&self, doc_id: DocumentId, expires_at: i64, signature_hex: &str) -> Result<(DocumentMeta, Vec<u8>), DocumentError>`
  - `infra::storage::{LocalFsStorageClient, StubVirusScanner, HmacUrlSigner}`
  - `infra::repos::PgDocumentRepo`

- [ ] **Step 1: Write failing unit tests in `infra/src/storage.rs` (pins Review Focus #1 & #3)**

Assert:
- `local_fs_rejects_non_uuid_storage_key` (`"../etc/passwd"` → error)
- `local_fs_put_get_delete_roundtrip_in_tempdir`
- `stub_virus_scanner_rejects_eicar_filename_and_payload` (`"EICAR-STANDARD-ANTIVIRUS-TEST-FILE"`)
- `hmac_signer_accepts_valid_signature_and_rejects_tampered_or_expired`

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --lib`
Expected: FAIL.

- [ ] **Step 2: Implement `infra::storage` and verify pass**

`LocalFsStorageClient::put` parses `Uuid::parse_str(key)` and writes atomically (temp file + rename inside `base_dir`). `HmacUrlSigner` signs `"{doc_id}:{expires_at}"` with HMAC-SHA256 and verifies via `Mac::verify_slice` (constant-time).
Run: `cargo test --manifest-path backend/Cargo.toml -p infra --lib`
Expected: PASS.

- [ ] **Step 3: Write failing `document_service_test.rs` (pins Review Focus #1, #2 & #3)**

Using `#[sqlx::test(migrations = "../../migrations")]` + tempdir:
- `upload_pdf_stores_under_uuid_key_creates_doc_and_audit_row`
- `upload_eicar_is_rejected_with_no_file_on_disk_and_no_db_row`
- `signed_download_returns_bytes_for_valid_url_and_rejects_tampered_or_expired`
- `upload_cleans_up_blob_when_db_insert_fails`

Run: `cargo test --manifest-path backend/Cargo.toml -p infra --test document_service_test`
Expected: FAIL.

- [ ] **Step 4: Implement `app::documents` and `PgDocumentRepo`, verify pass**

Run: `cargo test --manifest-path backend/Cargo.toml -p app -p infra`
Expected: PASS.

- [ ] **Step 5: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/Cargo.toml backend/Cargo.lock backend/crates/app/ backend/crates/infra/
git commit -m "feat(docs): add DocumentService, local storage stub, virus scan hook, and HMAC signing"
git push -u origin feat/phase-1d-documents-service
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.

---

### Task 3: Documents REST API, OpenAPI & Reusable `AttachmentUploader` UI

**Branch:** `feat/phase-1d-documents-api-ui`

**Files:**
- Modify: `backend/crates/api/Cargo.toml` (add `multipart` feature on `axum` / `axum-extra`)
- Modify: `backend/crates/api/src/{config.rs,error.rs,routes/mod.rs,openapi.rs,main.rs}`
- Create: `backend/crates/api/src/routes/documents.rs`
- Modify: `.env.example`, `docker-compose.yml`
- Test: `backend/crates/api/tests/documents_api_test.rs`
- Regenerate: `docs/openapi.json`, `frontend/src/api/schema.d.ts`
- Create: `frontend/src/components/AttachmentUploader.tsx`, `frontend/src/components/AttachmentUploader.test.tsx`

**Interfaces:**
- Consumes: `AuthUser`, `Authorizer`, `DocumentService` (Tasks 1–2 & Phases 1A–1B)
- Produces:
  - Extended `AppConfig`: `STORAGE_LOCAL_DIR` (default `./data/storage`), `DOWNLOAD_SIGNING_SECRET`, `DOWNLOAD_URL_TTL_SECS` (default `300`).
  - `docker-compose.yml`: `storage_data:/app/data/storage` volume + env vars on `api`.
  - Endpoints:
    - `POST /api/v1/documents` (protected multipart `file`; returns `201` `DocumentMeta`, `413 FILE_TOO_LARGE`, `422 VALIDATION_ERROR` / `INFECTED_FILE`)
    - `POST /api/v1/documents/{id}/download-url` (protected; returns `SignedDownloadUrl`)
    - `GET /api/v1/documents/{id}/download?exp=<unix>&sig=<hex>` (HMAC-authorized; sets `Content-Type`, `Content-Disposition: attachment; filename="<sanitized>"`, `X-Content-Type-Options: nosniff`; `403 INVALID_SIGNATURE` on tamper/expiry)
  - Frontend: `AttachmentUploader` (`{ onUploaded: (doc: DocumentMeta) => void; disabled?: boolean }`)

- [ ] **Step 1: Extend `AppConfig`, `.env.example`, and `docker-compose.yml`**

Ensure missing `DOWNLOAD_SIGNING_SECRET` returns a clear config error naming the var.

- [ ] **Step 2: Write failing `backend/crates/api/tests/documents_api_test.rs` (pins Review Focus #1 & #3)**

Assert:
- `upload_pdf_and_download_via_signed_url_sets_nosniff_and_attachment`
- `eicar_upload_returns_422`
- `oversized_upload_returns_413`
- `tampered_or_expired_signature_returns_403`
- `unauthenticated_upload_returns_401`

Run: `cargo test --manifest-path backend/Cargo.toml -p api --test documents_api_test`
Expected: FAIL.

- [ ] **Step 3: Implement `routes/documents.rs`, error mappings, OpenAPI registration, and regenerate schema**

Set `DefaultBodyLimit::max(MAX_ATTACHMENT_BYTES + 1024 * 1024)` (with explicit read cap returning clean JSON `413`).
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

- [ ] **Step 4: Write failing `AttachmentUploader.test.tsx`, implement `AttachmentUploader.tsx`, and run full local CI**

Test cases: rejects `.exe` and `>10 MB` client-side before `fetch`; uploads valid `.pdf` and invokes `onUploaded`; fetches signed download URL.
Run: `powershell -ExecutionPolicy Bypass -File scripts/verify-ci-local.ps1`
Expected: exits `0`.

- [ ] **Step 5: Request commit permission, then commit, push & open PR on GitHub**

Show branch, changed files, and proposed message; wait for explicit user approval before running:
```bash
git add -- backend/ .env.example docker-compose.yml docs/openapi.json frontend/
git commit -m "feat(docs): add document upload/signed-download API and AttachmentUploader UI"
git push -u origin feat/phase-1d-documents-api-ui
```
Open a PR and squash-merge on GitHub (never merge locally into `main`), then run `git switch main && git pull --ff-only origin main`.
