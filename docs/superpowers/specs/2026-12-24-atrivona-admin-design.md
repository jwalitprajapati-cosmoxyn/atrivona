# Atrivona Global — Admin Platform Design Specification

**Date:** 2026-12-24
**Status:** Draft — pending user approval
**Scope:** Single-release Admin Operations Portal & Backend APIs (localhost via Docker Compose + GitHub Actions CI; AWS deployment & CD deferred)

---

## 1. Intent & Why

Atrivona Global is a B2B agro import/export operations platform. Today, RFQ intake, vendor/forwarder sourcing, landed-cost pricing, customer quotations, order confirmations, purchase orders (POs), shipment tracking, invoicing, and margin tracking span emails and spreadsheets.

This specification defines the **end-to-end admin operations portal and backend APIs** built in a **single release** so staff can run the full 20-step RFQ-to-closure workflow inside one auditable, state-enforced system. It also establishes an AI-driven, **test-driven development (TDD)** workflow with industry-standard Git branching, pull requests, and continuous integration (CI) tailored for a solo developer.

Sources synthesized in this design (inlined below in Appendix A & B so this document is self-contained without needing external attachment files):
- `3_User_Connection (1).drawio` — actors and user stories `US-01`..`US-23`
- `2_End_to_End_Process.drawio` — 20-step process flow, invariants, and canonical state machines
- `1_Backend_Architecture.drawio` — layered modules, transactional outbox, Redis queue, scheduler, workers, and integration adapters
- `atrivona-admin-prototype.html` — admin UI layout, 5 core dashboards, 7 RBAC roles, HSN/pricing UX, multi-vendor allocation UX, and tracking cards

---

## 2. Scope: Goals, Non-Goals, Anti-Goals

### Goals
- Deliver the admin and backend capabilities of all 23 user stories (`US-01`..`US-23`) in one release, with zero "Phase 2 / Release 2" omissions inside the admin/backend boundary.
- Enforce the full 20-step RFQ-to-closure process and all canonical state machines from `2_End_to_End_Process.drawio`.
- Build the complete layered backend from `1_Backend_Architecture.drawio`: Controller → Service → Repository, PostgreSQL + transactional outbox, Redis queue (retries + dead-letter queue), scheduler, workers, and pluggable integration adapters.
- Deliver the React + TypeScript admin portal covering:
  - The 5 prototype dashboards: **Super-Dashboard**, **RFQ Dashboard**, **Vendor Dashboard**, **Freight-Forwarder Dashboard**, and **Order & OP Dashboard**.
  - Operational & admin screens: **Login**, **Review Queue**, **Master Data** (Customers, Vendors, Forwarders, Products/HSN/Tariffs), **Users** (with a central authorization policy hook; fine-grained RBAC deferred), **Content Pages Admin**, **Notifications**, **Audit Log Drawer**, and a local-only **Stub Simulator Panel** for exercising stubbed external events.
- Run the entire stack locally via `docker compose` and verify every PR via GitHub Actions CI.

### Non-Goals (Explicitly Deferred)
- **Fine-grained RBAC rules:** Role definitions, per-endpoint permissions, maker-checker approval rules, and role-based financial field masking will be designed in a dedicated follow-up session. The base release builds authentication, user accounts (with a `role` column/claim placeholder), and a central `Authorizer` middleware hook so fine-grained policies plug in later without refactoring controllers or services.
- **Public customer-facing website:** Public RFQ submission forms and published storefront pages are out of scope for now. Clean module boundaries (`ContentService`, `RfqService`) are preserved so public routes can be mounted later without refactoring.
- **AWS deployment, Terraform, and CD pipelines:** Cloud provisioning (VPC, RDS, ElastiCache, ECS Fargate, S3/CloudFront, ECR, Secrets Manager, OIDC) and automated CD are deferred to a post-local deployment milestone once the full application runs end to end on localhost.
- **Live third-party integrations/credentials:** Real providers for email (SES/Gmail/M365/IMAP), LLM classifier, forwarder tracking APIs, live customs tariff/FX feeds, S3 storage, and ClamAV are deferred. All integrations sit behind clean Rust traits with deterministic local stubs first so real adapters swap in later without changing business logic.

### Anti-Goals
- Skipping TDD or weakening, deleting, or ignoring tests to make CI pass.
- Using floating-point (`f64` / `f32`) arithmetic for any money, quantity-price, tax, duty, FX, or margin calculation.
- Bypassing state-machine guards or releasing vendor/freight POs before an order is confirmed and locked.
- Committing directly to `main` or bypassing CI checks.

---

## 3. Constraints

- **Tech stack:** Rust (backend API, domain, worker), React + TypeScript (admin frontend), PostgreSQL (primary DB), Redis (job queue), Docker & Docker Compose (local runtime), GitHub + GitHub Actions (SCM & CI).
- **Team size:** Solo developer — branch protection enforces green CI checks, squash-merge only, auto-deleted feature branches, and an AI + self-review checklist on every PR.
- **Development method:** Strict TDD (`Red → Green → Refactor`). Small PR-sized vertical slices targeting `< ~400` changed lines (excluding generated OpenAPI/TS client files and lockfiles).
- **Commits, branches & PRs:** GitHub Flow (trunk-based off `main`), short-lived branches (`feat/us-xx-...`, `fix/...`, `chore/...`), Conventional Commits (`test(...)`, `feat(...)`, `fix(...)`, `refactor(...)`, `chore(...)`, `docs(...)`). **Explicit user permission is required before every `git commit`**, and **PRs and merges happen exclusively on GitHub** (squash-merge on GitHub after CI passes; never merge branches into `main` locally). Sync local `main` via `git switch main && git pull --ff-only origin main`.
- **Tooling baseline on developer machine:** Git, Node.js, npm, Docker, Docker Compose, and GitHub CLI (`gh`) are installed; Rust toolchain (`rustup`/`rustc`/`cargo`) and `sqlx-cli` are installed before Phase 0 execution begins; `gh auth login` + remote repo connection are completed before pushing PRs.

---

## 4. Approaches Considered & Selected Approach

Microservices were ruled out up front: for a solo developer managing multi-entity atomic transactions (e.g., locking an order, generating OP number, drafting vendor POs, writing audit logs, and inserting outbox events in one DB transaction), distributed services add operational and testing overhead without benefit.

| Approach | Summary | Trade-offs |
|---|---|---|
| **1. Modular Monolith + Outbox + Redis** *(Selected)* | Single Cargo workspace (`domain`, `app`, `infra`, `api`, `worker`), Postgres transactional outbox, Redis queue with retries/DLQ, React/TS frontend. | Matches `1_Backend_Architecture.drawio` 1:1; clean crate boundaries for fast TDD; zero AWS cost while running locally via Docker Compose. Slightly more Compose/CI config than Postgres-only queue. |
| **2. Modular Monolith + Postgres-only Queue** | Same Cargo workspace and React frontend, replacing Redis with `SELECT ... FOR UPDATE SKIP LOCKED` job tables behind a `JobQueue` trait. | Fewer containers locally and lower future AWS cost, but diverges from the Redis queue specified in the architecture diagram. |
| **3. Single EC2 Docker Compose Host** | Identical codebase to Approach 1, targeting single-host Docker Compose deployment on AWS EC2. | Relevant only at AWS deployment time (now deferred); doesn't affect local architecture. |

**Selected approach:** **Approach 1 (Modular Monolith + Transactional Outbox + Redis Queue)** running locally with **Docker Compose** and verified by **GitHub Actions CI**. Keeping Redis in local Compose *(Our call)* costs nothing on localhost, takes ~5 lines of Compose configuration, matches `1_Backend_Architecture.drawio` 1:1 from Day 1, and leaves AWS deployment architecture completely open for when CD begins later.

---

## 5. Canonical Domain Model & State Machines

*(User decision: canonical states and allowed transitions come from `2_End_to_End_Process.drawio`, replacing the prototype's simplified status labels.)*

The admin UI renders these exact canonical statuses (with friendly formatting/badges) and groups them into intuitive filter chips.

### 5.1 RFQ (`rfqs`, `rfq_items`, `rfq_revisions`)
- **States:** `Received`, `UnderReview`, `Sourcing`, `Quoted`, `Confirmed`, `Closed`, `Cancelled`, `RejectedByClient`
- **Allowed transitions:**
  - `Received → UnderReview`
  - `UnderReview → Sourcing` (requires Incoterm, customer record, and HSN confirmed on all line items)
  - `UnderReview → Cancelled`
  - `Sourcing → Cancelled` *(Our call — permits cancelling when no viable vendor/freight quotes are received)*
  - `Sourcing → Quoted`
  - `Quoted → Confirmed` (via staff-verified customer confirmation)
  - `Quoted → RejectedByClient`
  - `Quoted → UnderReview` (customer requests revision — **retains the same RFQ reference**, increments `revision_number`, appends an entry to `rfq_revisions`; previously `Quoted`/`Selected` vRFQs are flagged `needs_requote` unless explicitly carried forward by staff)
  - `Confirmed → Closed` (when linked Order/OP closes)
- **Multi-product, multi-HSN line items:** Each RFQ contains **1:N `rfq_items`**, each with its own `product_id` (nullable for ad-hoc items), `name`, `sku`, `qty`, `unit`, `weight_kg`, `cbm`, `hsn_code`, `hsn_confirmed`, and optional `origin_country`. Every line item must have `hsn_confirmed = true` before `UnderReview → Sourcing`.
- **Unit matching *(Our call)*:** Vendor quotes and allocations must use the exact same unit as the corresponding `rfq_item.unit` (no automatic unit conversion).
- **Ad-hoc items & HSN confirmation *(Our call)*:** `rfq_items.product_id` is nullable so unlisted/new items can be quoted before catalog creation. Confirming an HSN code updates the RFQ item directly and offers an opt-in checkbox to save/update the canonical `products` record.
- **Notes:** Low-confidence inbound mail (`< 0.85`) enters a separate `review_queue_items` record before becoming an `UnderReview` RFQ (staff corrects extracted fields and promotes it). Manual intake (phone/in-person) creates the RFQ with mandatory `source` and `proof_ref` (free-text reference, optional attached document) and lands in `Received` or directly in `UnderReview`.

### 5.2 vRFQ — Vendor & Forwarder Quote Requests (`vendor_rfqs`, `vendor_rfq_items`, `freight_rfqs`)
- **States:** `Sent`, `PendingReply`, `Quoted`, `Selected`, `Rejected`, `QuoteExpired`
- **Allowed transitions:**
  - `Sent → PendingReply`
  - `PendingReply → Quoted`
  - `PendingReply → Rejected`
  - `Rejected → PendingReply` (resend / follow-up retry)
  - `Quoted → Selected`
  - `Selected → Quoted` *(Our call — unselect when staff switches quotes before customer confirmation)*
  - `Selected → QuoteExpired` *(Our call — backing quote expires past `valid_until` before confirmation; flags linked Draft/Sent quotation)*
  - `Quoted → QuoteExpired` (triggered by scheduler past `valid_until`)
  - `QuoteExpired → Quoted` (new/renewed quote submitted)
- **Vendor vRFQ structure (header + line items):**
  - Header `vendor_rfqs`: `rfq_id`, `vendor_id`, `revision_number`, `status`, `lead_time_days`, `pickup_point`, `valid_until`, `source` (`SystemVrfq | Email | Phone | Manual`), `proof_ref`, `reply_text`, `assigned_to`, `sent_at`, `responded_at` *(used by scorecard response-time metrics)*.
  - Lines `vendor_rfq_items`: `vendor_rfq_id`, `rfq_item_id`, `requested_qty`, `unit`, `available_qty`, `unit_price` (`Money`), `total_price` (`Money`, computed), `weight_kg`, `cbm`.
- **Fields on freight vRFQ (shipment-level):** `rfq_id`, `forwarder_id`, `mode`, `lane`, `incoterm`, `freight_cost` (`Money`), `insurance_cost` (`Money`), `transit_days`, `carrier`, `valid_until`, `source`, `proof_ref`, `reply_text`, `assigned_to`, `sent_at`, `responded_at` *(covers consolidated weight/CBM across the RFQ's line items)*.
- **Follow-up view:** `PendingReply`, `Rejected`, and `QuoteExpired` records surface in a dedicated **Pending & Rejected** section so staff can remind, resend, replace partner, or enter a quote manually.

### 5.3 Quotation (`quotations`, `quotation_versions`)
- **States:** `Draft`, `Approved`, `Sent`, `Accepted`, `Locked`, `Superseded`, `Expired`, `Rejected`, `RevisionNeeded`
- **Allowed transitions:**
  - `Draft → Approved`
  - `Approved → Draft` *(Our call — reopen to fix an error before sending)*
  - `Approved → Sent` (renders versioned PDF, stores snapshot, queues email send with idempotency key)
  - `Sent → Accepted` (via staff-verified confirmation)
  - `Sent → Superseded` (when a newer version `N+1` is sent)
  - `Sent → Expired` (scheduler past `valid_until`; parent RFQ stays `Quoted` until staff re-quotes, revises back to `UnderReview`, or cancels to `RejectedByClient`/`Cancelled`)
  - `Sent → Rejected` (client rejects; transitions parent RFQ to `RejectedByClient`)
  - `Accepted → Locked` (when order confirmation gate passes — terms agreed, partner quotes still valid, price unchanged)
  - `Accepted → RevisionNeeded` (when verification finds changed terms, expired partner quotes, or partner price drift — creates Draft version `N+1` and allows parent RFQ to return to `UnderReview` via `Quoted → UnderReview`)
- **Post-lock changed-terms decline *(Our call — handles `US-17` after `Locked`)*:** If a vendor declines a `Released` PO with **same terms**, the declined PO stays `Declined` and a replacement PO is drafted/released to another vendor without touching the quotation. If replacement requires **changed terms or higher cost**, the locked quotation spawns a new Draft version `N+1` (`amended_from_version_id`), the Order pauses further PO releases (`reconfirmation_pending = true`) while unaffected vendor POs remain active, and once the client reconfirms `N+1` the Order lock snapshot updates and replacement PO proceeds.
- **Immutability:** Every sent quotation version is an immutable snapshot storing `version`, `valid_until`, `currency`, `incoterm`, `fx_rates_snapshot_json`, `tariff_rates_snapshot_json`, `vendor_allocations_json`, `freight_quote_snapshot_json`, `commission_pct`, `landed_cost`, `duty_amount`, `margin_amount`, `tax_amount`, `sell_total`, and `pdf_document_id`.

### 5.4 Order / OP (`orders`, `ops`)
- **Cardinality *(Our call — matches process diagram & prototype)*:** Strictly **1:1** between `orders` and `ops` (creating/locking an order generates exactly one `OP-YYYY-NNNN`). An Order/OP may have **1:N `shipments`** (e.g., split vendor pickups or partial deliveries).
- **States:** `Confirmed`, `PoReleased`, `Collected`, `InTransit`, `Delivered`, `Closed`, `Cancelled`, `DeliveryException`
- **Allowed transitions:**
  - `Confirmed → PoReleased` (once all active drafted vendor POs & freight booking PO are released)
  - `PoReleased → Collected` (when goods across active shipments are collected; see aggregation rule below)
  - `PoReleased → Cancelled` *(allowed ONLY before any goods are collected — cascades cancellation to active POs via `voided_at` + `void_reason` without erasing fulfillment history)*
  - `Confirmed → Cancelled` *(allowed before PO release / collection — sets `voided_at` on any `Draft`/`Approved` POs)*
  - `Collected → InTransit`
  - `InTransit → Delivered` (only when all shipments are delivered in full, undamaged, with zero open exceptions)
  - `InTransit → DeliveryException` (when any `Partial | Short | Damaged | Return` exception is opened)
  - `DeliveryException → InTransit` (once all open exceptions on the OP's shipments are resolved)
  - `Delivered → Closed`: Allowed **only after 100% of customer receipts AND 100% of all linked partner payables (vendor POs, freight POs, and any recorded duty/customs bills) are marked `Paid`**.
- **Multi-shipment OP aggregation *(Our call)*:** `OpService` computes the OP stage across active (non-cancelled) shipments: if any has an open exception → `DeliveryException`; else if all are `Delivered` → `Delivered`; else if any is `ExportCustoms | InTransit | ImportCustoms` → `InTransit`; else if all are `Collected` (or beyond) → `Collected`; else remains `PoReleased`.
- **Single-writer invariant:** `OpService` is the **sole writer** of OP status. `ShipmentService` and `TrackingService` emit/report domain events to `OpService`; they never update `ops.status` directly.
- **Order lock:** Created atomically when a quotation transitions `Accepted → Locked`. Freezes line items, quantities, vendor allocations, freight quote, sell price, currency, expected delivery date, and Incoterm/payment terms.

### 5.5 Vendor PO & Freight PO (`purchase_orders`, `purchase_order_items`)
- **Multi-line grouping:** Locking an order groups allocated `rfq_items` **per vendor** into one `purchase_orders` header per distinct vendor containing **1:N `purchase_order_items`** (`po_id`, `rfq_item_id`, `vendor_rfq_item_id`, `qty`, `unit`, `unit_price`, `line_total`), plus one Freight PO for the forwarder.
- **Fulfillment states:** `Draft`, `Approved`, `Released`, `Accepted`, `Fulfilled`, `Declined`
- **Allowed transitions:**
  - `Draft → Approved` (blocked unless linked `order.status == Confirmed` and `quotation.status == Locked` — or `order.status == PoReleased` specifically for a replacement PO following a `Declined` PO with `reconfirmation_pending = false`)
  - `Approved → Released`
  - `Released → Accepted`
  - `Released → Declined` (requires replacement workflow covering that PO's line items, assignable to 1+ replacement vendors: same terms → draft & release replacement PO(s); changed terms → amend quotation & require client reconfirmation)
  - `Accepted → Fulfilled`
- **Order cancellation effect *(Our call)*:** Because the diagram omits a `Cancelled` PO state, cancelling an Order in `Confirmed`/`PoReleased` sets `voided_at` and `void_reason` on all non-`Declined` POs for that order, blocking further transitions without adding states outside the diagram.
- **Orthogonal Billing/Settlement status** *(Our call — preserves the prototype's PO invoice tracking without mixing billing into the diagram's fulfillment state machine)*:
  - Field `billing_status`: `Unbilled | InvoiceReceived | InvoicePaid` (managed by `PaymentService` / `FinanceController`).
  - Allowed billing transitions: `Unbilled → InvoiceReceived → InvoicePaid`.

### 5.6 Shipments, Tracking & Exceptions (`shipments`, `tracking_events`, `delivery_exceptions`)
- **Canonical tracking stages:** `Booked → Collected → ExportCustoms → InTransit → ImportCustoms → Delivered`.
- **Event mapping:** Both manual admin updates (`US-18`) and forwarder API events (`US-20`, via `ForwarderClient`) map raw provider event codes into these 6 canonical stages and forward mapped transitions to `OpService`.
- **Delivery exceptions (`US-19`):**
  - `kind`: `Partial | Short | Damaged | Return`
  - `status`: `Open | Resolved`
  - `resolution`: `Claim | Resend | Credit` (required to resolve)
  - An open exception keeps the OP in `DeliveryException` and blocks transitioning to `Delivered` until resolved with audit proof.
  - **Resolution effects *(Our call)*:** `Resend` attaches a replacement shipment under the same OP; `Credit` issues a separate immutable `CreditNote` document linked to the `FinalInvoice` (never mutating an issued invoice); `Claim` records carrier/vendor claim reference and settlement amount without rewriting PO fulfillment history.

### 5.7 Invoices, Credit Notes & Documents (`invoices`, `credit_notes`, `documents`)
- **Invoice types & timing** *(from process diagram steps 16 & 18)*:
  - `CommercialInvoice` (paired with generated Packing List for customs; issued after goods are collected / pre-export in `Collected` or `InTransit`; number format `CI-YYYY-NNNN`)
  - `FinalInvoice` (linked to Order & OP, PDF emailed to customer; issued at `Delivered` or later; number format `INV-YYYY-NNNN`)
  - `CreditNote` *(Our call)*: linked to a `FinalInvoice` when an exception resolves via `Credit` (number format `CN-YYYY-NNNN`).
- Issued invoices are immutable; corrections use a void record + replacement invoice (`voided_at` / `replaces_invoice_id`) or a `CreditNote`. Independent PostgreSQL sequences ensure separate type numbering (`US-21`).

---

## 6. Non-Negotiable Business Rules & Pricing Math

1. **No PO before confirmation:** Creating/approving/releasing any vendor PO or freight booking PO is rejected (HTTP `409 Conflict` / domain error) unless the linked quotation is `Locked` and the order is `Confirmed`.
2. **Cancel only before collection:** Order cancellation is permitted in `Confirmed` and `PoReleased`, and rejected from `Collected` onward.
3. **Multi-line, multi-vendor quantity allocation:** Allocations are stored per `(quotation_version_id, rfq_item_id, vendor_rfq_item_id)`. Sending a customer quotation requires: for **every** `rfq_item`, `sum(allocated_qty) == rfq_item.qty` (matching unit), `allocated_qty <= vendor_rfq_item.available_qty`, and a selected freight quote. Locking the order drafts one multi-line Vendor PO per distinct vendor plus one Freight PO.
4. **Pricing & Multi-currency FX (`rust_decimal`, zero `f64`):**
   - `Money { amount: Decimal, currency: CurrencyCode }` (ISO 4217 uppercase 3-letter code; stored as `NUMERIC(18, 4)` + `CHAR(3)` in PostgreSQL *(Our call)*).
   - Every vendor allocation and freight/insurance component is converted into the quotation currency using the `TariffFxClient` FX rate snapshotted on that quotation version (`fx_rate` stored with timestamp and source).
   - **Per-line Duty & Tax:** Each line `i` resolves its own `(duty_pct_i, tax_pct_i)` from `DutyService` / `TariffFxClient` keyed by `(rfq_item.hsn_code, destination_country, origin_country?, effective_date)` *(nullable `origin_country` wildcard fallback, Our call)*.
   - **Incoterm duty rule** *(Our call — configurable per Incoterm)*: `DDP` includes destination import duty in `landed_cost`; non-duty-paid terms (`EXW`, `FOB`, `CFR`, `CIF`) default to applying the HSN duty estimate only when marked `include_duty_in_quote = true` (default `true` in UI to match prototype transparency, with the applied flag snapshotted on the quotation version).
   - **Formulas (evaluated in quotation currency, per line `i`):**
     - `line_goods_i = sum_v(alloc_qty_{i,v} * converted_unit_price_{i,v})`
     - `line_duty_i = line_goods_i * (duty_pct_i / 100)` *(when applicable per Incoterm rule)*
     - Shipment-level `freight_ins = converted_freight + converted_insurance` is allocated proportionally across lines by `line_goods_i / total_goods` *(value-proportional CIF valuation basis, Our call; any rounding-cent remainder is assigned to the largest line so `sum(line_freight_ins_i) == freight_ins` exactly)*.
     - `line_landed_i = line_goods_i + line_freight_ins_i + line_duty_i`
     - `line_margin_i = line_landed_i * (commission_pct / 100)` *(single quotation-wide commission %, Our call)*
     - `line_pre_tax_sell_i = line_landed_i + line_margin_i`
     - `line_tax_i = line_pre_tax_sell_i * (tax_pct_i / 100)` *(supports `0%` for zero-rated exports)*
   - **Quotation totals** are exact sums of the rounded line components:
     - `goods_cost = sum(line_goods_i)`, `duty = sum(line_duty_i)`, `landed_cost = sum(line_landed_i)`, `margin = sum(line_margin_i)`, `pre_tax_sell = sum(line_pre_tax_sell_i)`, `tax = sum(line_tax_i)`, `sell_total = pre_tax_sell + tax`.
   - **Rounding** *(Our call)*: `RoundingStrategy::MidpointAwayFromZero` (half-up) to 2 decimal places per line component so displayed breakdown lines always sum exactly to `landed_cost`, `pre_tax_sell`, and `sell_total`.
     - *Single-line check:* For a single-line RFQ, `line_freight_ins_1 == freight_ins` and the formula collapses identically to prototype `QT-2026-8801` (Cashew, 12 MT, HSN `08013220`, USD): `goods = 64,200.00`, `freight = 4,850.00`, `insurance = 640.00`, `duty (3%) = 1,926.00`, `landed_cost = 71,616.00`, `margin (16%) = 11,458.56` (prototype rounded to whole dollar `11,459`), `pre_tax_sell = 83,074.56`, `tax (8%) = 6,645.96`, `sell_total = 89,720.52` (whole-dollar prototype total: `89,721`). Exact arithmetic tests cover both line-sum invariants and half-up rounding boundaries.
5. **Actual vs Quoted Margin (`US-22`):** Computed per order and aggregated for the Super-Dashboard:
   - **Tax-excluded, cash-paid basis:** Pass-through sales tax is excluded from both quoted and actual profit so comparison is apples-to-apples:
     - `quoted_profit = pre_tax_sell - landed_cost`
     - `net_customer_receipts = sum(paid CustomerReceipt net of tax portion)`
     - `actual_cost = sum(paid VendorBill) + sum(paid FreightBill) + sum(paid DutyBill)` *(cash-paid settlement aligned with 100%-paid order closure; unpaid `InvoiceReceived` bills are shown separately as "Pending Payables", Our call)*
     - `actual_profit = net_customer_receipts - actual_cost`
   - **Partial & multi-currency payments *(Our call)*:** `payments` stores installment rows (`CustomerReceipt | VendorBill | FreightBill | DutyBill`) with `Money` amount + `fx_rate_to_usd` snapshotted on payment date so partial and cross-currency settlements sum cleanly in reporting currency `USD`.
6. **Auditability & Manual Entry Proof:** Every mutating HTTP endpoint and worker-initiated state change writes an immutable `audit_logs` row **in the same PostgreSQL transaction**: `id`, `actor_id`, `actor_role`, `occurred_at`, `module`, `action`, `entity_type`, `entity_id`, `channel` (`Api | Email | Phone | InPerson | Worker | Scheduler`), `proof_ref`, `metadata_json`. Manual entries (manual RFQ, manual quote, manual confirmation, manual tracking event, delivery exception resolution, payment record) require non-empty `proof_ref` (free-text reference such as call/email/thread ID, validated in DTO and domain service) with **optional** uploaded file attachment(s) (`document_ids`, *(Our call)*).
7. **Idempotency:**
   - Inbound mail/RFQ intake deduplicates on `(source, external_message_id)` unique constraint.
   - vRFQ dispatch uses `(rfq_id, partner_kind, partner_id, revision_number)` uniqueness on the header and `(vendor_rfq_id, rfq_item_id)` uniqueness on `vendor_rfq_items` so retries never send duplicates.
   - Outbound PDF/email send worker records an `outbound_deliveries` row keyed by `idempotency_key` before calling `MailClient`.
8. **Review Queue & Inbound Confirmation (`US-03`, `US-14`):** Inbound email classified with `confidence < 0.85` *(Our call, configurable via env)* or missing required fields goes to `review_queue_items` for staff correction before entering `rfqs`. Inbound **customer confirmation emails (`US-14`) never auto-lock orders in the worker** — per `US-14` (*"Staff verify before lock"*), they surface as pending-verification confirmation records for staff to verify terms, validity, and price before locking.
9. **Partner reply matching (`US-07`):** Inbound vendor/forwarder email replies must match both the partner's registered email address/domain **and** the tagged RFQ/vRFQ reference or email thread ID. For common public webmail domains (e.g., `gmail.com`, `outlook.com`, `yahoo.com`), **exact registered email address match** is required *(Our call)*; unmatched or ambiguous replies route to the Review Queue for manual linking.
10. **Human-readable reference numbering** *(Our call)*: PostgreSQL sequences formatted as:
    `RFQ-YYYY-NNNN`, `VQ-YYYY-NNNN`, `FQ-YYYY-NNNN`, `QT-YYYY-NNNN`, `ORD-YYYY-NNNN`, `OP-YYYY-NNNN`, `PO-V-YYYY-NNNN`, `PO-F-YYYY-NNNN`, `CI-YYYY-NNNN`, `INV-YYYY-NNNN`, `CN-YYYY-NNNN`.

---

## 7. Authentication, Authorization Hook & Security

- **Password hashing:** `argon2` (Argon2id with per-user random salt).
- **Session & tokens** *(Our call)*: Short-lived JWT access token (`15 min`, HS256 with env secret locally, pluggable key config for prod later) + rotating opaque refresh token (`7 days`, stored SHA-256 hashed in `refresh_tokens` table for revocation/logout). Delivered via `httpOnly; SameSite=Lax` cookies (`Secure` flag toggled by config for non-localhost HTTPS), with `Authorization: Bearer <token>` also accepted for API tests and tooling.
- **Bootstrap admin user** *(Our call)*: CLI/env-gated seed command creates the initial `admin` user and realistic sample dataset on local dev (never hardcoded credentials in migrations).
- **Authorization & Deferred RBAC:**
  - `users` includes a `role` column (default `admin` initially) included in JWT claims and audit logs.
  - Every protected route passes through a central `Authorizer` policy middleware hook.
  - Fine-grained RBAC rules (role definitions, per-endpoint permissions, maker-checker/approval thresholds, and financial field visibility) will be designed in a dedicated follow-up session; until then, any authenticated active user passes the policy hook while every write is fully attributed in `audit_logs`.

- **Attachments & upload safety:** Middleware validates allowlist MIME types & extensions (`pdf`, `png`, `jpg`/`jpeg`, `csv`, `xlsx`, `docx`), enforces max file size (`10 MB`, *(Our call)*), runs a `VirusScanner` trait (`StubVirusScanner` locally), and stores files via `StorageClient` (never trusting client-supplied filenames on disk; keys are UUIDs). Downloads return HMAC-signed time-limited URLs.
- **Request validation & error handling:** Typed domain/app errors map consistently to HTTP status codes (`400`, `401`, `403`, `404`, `409`, `422`, `500`) with a uniform JSON error envelope `{ code, message, field_errors?, request_id }`. No `unwrap()`/`expect()` on runtime paths.
- **Admin-only routes & rate limiting:** All `/api/v1/*` routes except `/api/v1/health`, `/api/v1/auth/login`, `/api/v1/auth/refresh`, and `/api/v1/openapi.json` require valid JWT auth. Rate-limit login attempts via Tower middleware.

---

## 8. Backend Architecture & Crate Boundaries

Cargo workspace under `backend/`:

```text
backend/
├─ Cargo.toml
├─ migrations/              # SQLx PostgreSQL migrations
├─ .sqlx/                   # Offline query cache for CI
└─ crates/
   ├─ domain/               # Pure business logic: Money, Currency, State Machines, Pricing Engine, Errors (NO I/O)
   ├─ app/                  # Use-case services + Repository & External Adapter traits
   ├─ infra/                # SQLx Postgres repos, Outbox writer/reader, Redis queue, Local stub adapters, PDF renderer
   ├─ api/                  # Axum REST controllers, JWT/RBAC/Audit/Validation middleware, utoipa OpenAPI spec
   └─ worker/               # Binary hosting Outbox Relay, Scheduler, and Redis Job Workers
```

### Service Modules (1:1 with `1_Backend_Architecture.drawio`)
1. **Auth / User / Audit:** `AuthService`, `UserService`, `AuditService` → `/api/v1/auth`, `/api/v1/users`, `/api/v1/audit-logs`
2. **Customer:** `CustomerService` → `/api/v1/customers`
3. **RFQ / Mail Intake / Review Queue:** `RfqService`, `MailIntakeService`, `ReviewQueueService` → `/api/v1/rfqs`, `/api/v1/reviews`
4. **Sourcing:** `VendorService`, `FreightService`, `FollowUpService` → `/api/v1/vendors`, `/api/v1/forwarders`, `/api/v1/sourcing`
5. **Product / HSN / Duty:** `ProductService`, `HsnService`, `DutyService` → `/api/v1/products`, `/api/v1/hsn`, `/api/v1/tariffs`
6. **Quotation / Confirmation:** `PricingService`, `QuotationService`, `ConfirmationService` → `/api/v1/quotations`, `/api/v1/confirmations`
7. **Order / PO / OP:** `OrderService`, `PoService`, `OpService` → `/api/v1/orders`, `/api/v1/pos`, `/api/v1/ops`
8. **Shipment / Tracking:** `ShipmentService`, `TrackingService` → `/api/v1/shipments`
9. **Finance / Documents:** `InvoiceService`, `PaymentService`, `DocumentService` → `/api/v1/invoices`, `/api/v1/payments`, `/api/v1/documents`
10. **Content / Notifications / Dashboard:** `ContentService`, `NotificationService`, `DashboardService` → `/api/v1/content`, `/api/v1/notifications`, `/api/v1/dashboard`
    - *Content Pages (`US-23`, Our call):* Simple admin CRUD (`slug`, `title`, `markdown_body`, `status: Draft | Published`, `updated_by`, `updated_at`) — no rich-text editor, media library, version history, or i18n in this release.
    - *Notifications (Our call):* Per-user in-app feed (`user_id`, `kind`, `title`, `entity_ref`, `read_at`) plus optional stubbed internal email via `MailClient`.
    - *Partner Rating Scorecards (Our call):* 1.0–5.0 scores on `price`, `reliability`, `quality`, and `responsiveness`/`tracking` combining derived operational metrics (`on_time_pct`, `orders_completed`/`shipments_handled`, `avg_response_hrs`, `claims_free_pct`) with optional manual staff rating overrides stored in `partner_ratings`.
11. **Local Dev Simulator** *(enabled only when `APP_ENV=local`, *(Our call)*)*: `/api/v1/dev/simulate/*` to inject stubbed inbound emails (RFQ, vendor reply, forwarder reply, client confirmation), trigger forwarder tracking updates, push tariff/FX updates, and run scheduler jobs on demand.

### Transactional Outbox, Redis Queue, Scheduler & Workers
- **Outbox pattern:** Any service action that triggers async work (e.g., send vRFQ email, render quotation PDF, send final invoice, notify staff) inserts an event row into `outbox_events` **within the same PostgreSQL transaction** as the domain mutation and audit log.
- **Outbox Relay (`worker`):** Polls unpublished `outbox_events` rows (`FOR UPDATE SKIP LOCKED`), pushes jobs into Redis streams/lists (`LPUSH` / Streams consumer group — Redis Streams chosen *(Our call)* for ack + crash recovery), and marks the outbox row `published_at`.
- **Retries & Dead-Letter Queue (DLQ):** Failed jobs retry with exponential backoff (default max 5 attempts *(Our call)*). Exhausted jobs move to a Redis DLQ **and** record a row in `dead_letter_jobs` in Postgres so admins can inspect/replay failures.
- **Scheduler (`worker`):** Periodic jobs configurable via env (with sensible local intervals):
  - Mailbox poll (`MailClient::fetch_inbound`)
  - Follow-up reminders for `PendingReply` vRFQs
  - Expiry sweep for `Quoted` vRFQs and `Sent` quotations past `valid_until`
  - Forwarder tracking sync for active shipments
  - Tariff & FX snapshot refresh (`TariffFxClient`)
- **Workers (`worker`):** Mail intake + classification, PDF generation + outbound send (idempotent), tracking sync (feeds `OpService`), tariff/FX refresh, reminders & expiry notifications.

### Pluggable Integration Adapters (`crates/app` traits, `crates/infra` local stubs)
| Trait | Local Stub Implementation | Notes |
|---|---|---|
| `MailClient` | `StubMailClient` | In-memory/DB-backed inbox & outbox table so sent emails and injected inbound replies are inspectable in the UI/tests. |
| `ClassifierClient` | `StubClassifierClient` | Deterministic rule-based parser extracting intent, items, quantities, Incoterm, dates, and configurable confidence score (allows testing both high-confidence intake and low-confidence Review Queue routing). |
| `ForwarderClient` | `StubForwarderClient` | Returns deterministic scripted tracking event sequences per tracking number and supports injected exception events. |
| `TariffFxClient` | `StubTariffFxClient` | Seeded HSN duty/tax table (seeded with the prototype's HSN codes + countries) and deterministic FX rates (`USD`, `EUR`, `GBP`, `INR`, `AED`, `JPY`, `AUD`) with timestamps. |
| `StorageClient` | `LocalFsStorageClient` | Stores private files under a local Docker volume and serves downloads via HMAC-signed short-lived API URLs. |
| `VirusScanner` | `StubVirusScanner` | Deterministic pass (plus rejects test filename/marker `EICAR` so scan-failure path is TDD-tested). |
| `PdfRenderer` | `BasicPdfRenderer` *(using `printpdf` or `genpdf`)* | Generates real valid PDF bytes for Quotations, Vendor POs, Commercial Invoices, Packing Lists, and Final Invoices. |

### OpenAPI Contract Pipeline
- `crates/api` annotates routes and DTOs with `utoipa` and exposes `GET /api/v1/openapi.json` plus a CLI subcommand/binary (`export-openapi`) that writes `docs/openapi.json` without needing a running server.
- CI checks that `docs/openapi.json` and the generated TypeScript client in `frontend/src/api/schema.d.ts` match the current Rust code (zero drift).

---

## 9. Frontend Architecture (`frontend/`)

- **Stack:** Vite + React + TypeScript, React Router, TanStack Query (server state & cache invalidation), React Hook Form + Zod (form validation), `openapi-typescript` + `openapi-fetch` (typed client generated from `docs/openapi.json`).
- **Visual language:** Clean light enterprise operations theme matching `atrivona-admin-prototype.html` (color tokens, tabular numerals, sticky left sidebar, topbar, segmented sub-tabs, filter chips, modals, slide-over audit drawer, inline SVG/chart components), **updated to display canonical `2_End_to_End_Process.drawio` statuses** across every badge, filter chip, and workflow button.
- **Navigation & Views (auth-gated, ready for future RBAC):**
  1. **Login** (email/password; session restore via refresh cookie)
  2. **Super-Dashboard** (KPI cards, pipeline overview across canonical stages, needs-attention queue, recent deals, Month/Q4/YTD financial analysis & actual vs quoted margin)
  3. **RFQ Dashboard** (status chips, search, manual RFQ create with proof, Review Queue tab for low-confidence/unmatched emails, RFQ detail modal with Details/HSN Confirmation, Multi-Vendor Sourcing Dispatch, Revision History, and Live FX/HSN Quotation Calculator)
  4. **Vendor Dashboard** (Quotations tab with Pending/Rejected follow-up section & manual entry, Vendor POs tab showing fulfillment + billing status, Vendor Rating Analysis tab)
  5. **Freight-Forwarder Dashboard** (Quotations tab, Freight POs & Live Tracking cards with stage bar + raw provider payload viewer + exception logging, Forwarder Rating Analysis tab)
  6. **Order & OP Dashboard** (Confirmation gate, Order lock & OP creation, Vendor-split & Freight PO release/replace, Shipping & Delivery Exceptions, Commercial Invoice/Packing List & Final Invoice issuance, Receipts/Bills & actual vs quoted margin)
  7. **Master Data** (Customers, Vendors, Forwarders, Products/HSN & Tariff Rates)
  8. **Admin** (Users — role placeholder ready for future RBAC, Content Pages CRUD/publish toggle, Notifications center, Audit Log drawer, Local Stub Simulator panel visible only when backend reports `env=local`)

---

## 10. Local Runtime, Testing, TDD & CI Strategy

### Local Runtime (`docker-compose.yml`)
Services:
- `postgres` (`postgres:16-alpine`, persistent volume, healthcheck)
- `redis` (`redis:7-alpine`, persistent volume, healthcheck)
- `api` (Rust Axum server on `:8080`, runs migrations on startup in local dev or via dedicated migrate command, `GET /api/v1/health` checks DB + Redis connectivity)
- `worker` (Rust worker binary running outbox relay, scheduler, and queue consumers)
- `web` (Vite dev server / Nginx build on `:5173`, proxying `/api` to `api`)

Developers can also run only `docker compose up -d postgres redis` and execute `cargo test` / `npm run test` directly on the host machine for fast feedback.

### Testing Pyramid (TDD Mandatory on Every PR)
| Layer | Purpose | Tooling |
|---|---|---|
| **Domain unit tests** | State-machine allowed & forbidden transitions, `Money`/FX math, rounding, multi-vendor allocation, invariants (e.g., no PO before confirmation, cancel only before collection). | `cargo test -p domain`, `proptest` |
| **Repository integration tests** | SQL constraints, unique dedupe/idempotency keys, sequence numbering, revision retention, atomic domain+audit+outbox transaction rollback. | `#[sqlx::test]` (fresh isolated DB per test) |
| **API integration tests** | Auth/JWT/refresh rotation, `Authorizer` middleware enforcement (`401` unauthenticated / pluggable policy tests, ready for full role matrix once RBAC is designed), DTO validation, error envelope mapping, file upload allowlist/size/scan rejection, `utoipa` schema generation. | `tower::ServiceExt::oneshot` against real Postgres |
| **Worker & Outbox tests** | Outbox relay publishes once, Redis ack/retry/DLQ on failures, duplicate email/PDF prevention, expiry/reminder sweeps, tracking event → `OpService` single-writer update. | `cargo test -p worker` against real Postgres + Redis |
| **Frontend component tests** | Role-gated navigation & disabled controls, filter chips, forms/Zod validation, live pricing preview, canonical status badge mapping, error states. | Vitest, React Testing Library, MSW |
| **End-to-end tests** | Critical user journeys against the live local Docker Compose stack: login → stubbed email RFQ → review queue → confirm HSN → multi-vendor vRFQ & quotes → versioned quote PDF → confirm & lock order → release POs → vendor decline/replace → ship & exception → commercial + final invoice → receipts/bills → actual vs quoted margin on Super-Dashboard. | Playwright |

### GitHub Actions CI (`.github/workflows/ci.yml`)
Runs on every pull request targeting `main` and every push to `main`:
1. **`backend-check`** (with Postgres 16 + Redis 7 service containers):
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - `SQLX_OFFLINE=true cargo check --workspace --all-targets`
2. **`frontend-check`**:
   - `npm ci`
   - `npm run lint`
   - `npm run typecheck`
   - `npm run test -- --run`
   - `npm run build`
3. **`openapi-drift`**:
   - Runs `export-openapi` and `openapi-typescript`, fails if `git diff --exit-code docs/openapi.json frontend/src/api/schema.d.ts` reports drift.
4. **`docker-build`**:
   - Verifies both `backend/Dockerfile` (`api` & `worker` targets) and `frontend/Dockerfile` build cleanly with layer caching.

*(CD / AWS deployment workflows are intentionally omitted until the post-local AWS milestone.)*

### Repository Conventions & `AGENTS.md`
Phase 0 commits an `AGENTS.md` at repo root instructing every AI session to:
- Never commit directly to `main` and never merge into `main` locally; always branch, push, open a PR, and squash-merge exclusively on GitHub (sync local `main` with `git pull --ff-only origin main`).
- Ask for explicit user permission before every `git commit` (presenting the target branch, changed files summary, and proposed Conventional Commit message).
- Never write production code without a failing test first (`Red → Green → Refactor`).
- Never weaken, skip, or delete a failing test to satisfy CI.
- Never use `f64`/`f32` for money or bypass state machines / `OpService` single-writer rule / audit hooks.
- Include the story ID (`US-xx`), test evidence, and migration/rollback notes in every PR using `.github/pull_request_template.md`.

---

## 11. Single-Release Local Build Roadmap (Small Sub-Phase Plans)

Phase 0 executes as a single walking-skeleton plan. From Phase 1 onward, every phase is split into small, vertical sub-phase plans (`A`, `B`, `C`, ...) of 1–3 focused PRs each (backend + tests + OpenAPI + UI). Executing every sub-part of a phase in order produces the complete phase seamlessly.

- **Phase 0 — Walking Skeleton & CI:** Repo layout, `AGENTS.md`, PR template, `.editorconfig`, `docker-compose.yml` (`postgres`, `redis`), Cargo workspace (`domain`/`app`/`infra`/`api`/`worker`), first failing test → `GET /api/v1/health` (DB + Redis check), Vite + React + TS shell matching prototype theme, OpenAPI export & TS client gen, `backend/Dockerfile` & `frontend/Dockerfile`, `.github/workflows/ci.yml`, GitHub branch protection checklist. *(Unchanged — single plan.)*
- **Phase 1 — Auth, Authorization Hook, Audit & Attachments:**
  - `1A` Auth Core & Login Flow (`users`, `refresh_tokens`, Argon2id, JWT + rotating cookies, login rate limit, `seed-admin` CLI, `LoginPage`, `AuthContext`, `ProtectedRoute`, single-flight `401` refresh interceptor)
  - `1B` Immutable Audit Trail & `Authorizer` Hook (`audit_logs` + DB immutability trigger, `insert_audit_log_tx`, central `Authorizer` middleware hook, `GET /api/v1/audit-logs`, `AuditDrawer`)
  - `1C` Users Management (transactional `UserService`, refresh-token revocation on deactivation, `/api/v1/users`, `UsersPage`)
  - `1D` Validated Attachments & Signed Downloads (`documents`, MIME/magic-byte/10 MB/traversal checks, `LocalFsStorageClient`, `StubVirusScanner`, HMAC signed URLs, `AttachmentUploader`)
- **Phase 2 — Master Data & Tariffs:**
  - `2A` Customers (`US-04`)
  - `2B` Vendors & Forwarders
  - `2C` Products, HSN & `TariffFxClient` Stub (`tariffs` + FX tables)
- **Phase 3 — RFQ Lifecycle & Review Queue:**
  - `3A` RFQ State Machine & Multi-Product/Multi-HSN Manual Intake (`US-01`)
  - `3B` RFQ Revisions (same ref) & Per-Line HSN/Incoterm Confirmation Gate (`US-02`)
  - `3C` Review Queue (`US-03` admin side) & RFQ Dashboard Completion
- **Phase 4 — Sourcing:**
  - `4A` Idempotent Multi-Line vRFQ Dispatch (`vendor_rfqs` + `vendor_rfq_items`, `US-05`)
  - `4B` Manual Vendor & Freight Quote Entry with Proof (`US-08`)
  - `4C` Pending/Rejected/Expired Follow-Up & Per-Line Multi-Vendor Quantity Allocation (`US-06`)
- **Phase 5 — Pricing, FX & Versioned Quotations:**
  - `5A` Pure Multi-HSN FX/Incoterm Pricing Engine (`Money` + `rust_decimal` + `proptest`, `US-09`)
  - `5B` Immutable Versioned Quotations & Customer Revise/Reject/Expire (`US-10`, `US-11`, `US-12`)
  - `5C` Quotation PDF Generation (`DocumentService` + `BasicPdfRenderer` + signed URLs) & Calculator UI
- **Phase 6 — Confirmation & Order/OP:**
  - `6A` Confirmation Capture & Terms/Validity/Price Verification Gate (`US-13`, `US-14` admin side)
  - `6B` Atomic Order Lock, `OP-YYYY-NNNN` Generation & `OpService` Single-Writer Core (`US-15`)
- **Phase 7 — Purchase Orders:**
  - `7A` Multi-Line Vendor & Freight PO Drafting + Confirmed-Order Release Gate (`US-16`)
  - `7B` Partner Accept/Fulfill & Vendor Decline Replacement Flow (`US-17`)
  - `7C` PO Billing Status & Vendor/Freight PO Dashboard Tabs
- **Phase 8 — Shipment, Tracking & Exceptions:**
  - `8A` Shipments, 6-Stage Canonical Tracking (`ForwarderClient` stub + manual) & `OpService` Aggregation (`US-18`, `US-20`)
  - `8B` Delivery Exceptions (`Partial | Short | Damaged | Return` → `Claim | Resend | Credit`, `US-19`)
- **Phase 9 — Finance & Documents:**
  - `9A` Commercial Invoice + Packing List (`CI-YYYY-NNNN`), Final Invoice (`INV-YYYY-NNNN`) & Credit Notes (`CN-YYYY-NNNN`) (`US-21`)
  - `9B` Installment Receipts, Partner Bills & 100%-Paid Order Closure Gate
  - `9C` Tax-Excluded Actual vs. Quoted Margin (`US-22`) & Order Finance UI
- **Phase 10 — Async Automation, Content & Simulator:**
  - `10A` Transactional Outbox Relay, Redis Streams Queue, Retries & DLQ Inspector/Replay
  - `10B` Scheduler, Expiry/Reminder/Tracking/Tariff-FX Workers & Idempotent PDF/Email Send Worker
  - `10C` Inbound Mail Intake & Classifier Workers (`StubMailClient`, `StubClassifierClient`, `US-03`, `US-07`, `US-14`)
  - `10D` Notifications, Admin Content CRUD (`US-23`) & Local Stub Simulator Panel
- **Phase 11 — Super-Dashboard, Scorecards & E2E:**
  - `11A` Super-Dashboard KPIs, Month/Q4/YTD Financial Charts & Vendor/Forwarder Scorecards
  - `11B` Full-Stack Playwright E2E Suite (Complete RFQ → Closed Journey)
- **Post-Local Milestone (Deferred):** AWS deployment, Terraform IaC (VPC, RDS, ElastiCache, ECS Fargate, ALB, S3/CloudFront, ECR, Secrets Manager), GitHub OIDC CD pipeline, and swapping stub adapters for real providers.

---

## 12. Our Calls (Defaults to Confirm) & Left to the Builder

### Our Calls (Please review — override any of these if needed)
- **Redis included in local Docker Compose from Day 1** using **Redis Streams** for consumer acks, crash recovery, retries (default max 5 attempts), and DLQ backed by a Postgres `dead_letter_jobs` table.
- **Separate PO `billing_status` field** (`Unbilled | InvoiceReceived | InvoicePaid`) orthogonal to the process diagram's fulfillment state machine (`Draft | Approved | Released | Accepted | Fulfilled | Declined`).
- **Money storage & rounding:** `NUMERIC(18, 4)` + `CHAR(3)` ISO 4217 currency code in Postgres; `rust_decimal` with `MidpointAwayFromZero` rounding to 2 decimal places per component line.
- **Strict unit matching:** Vendor quotes (`vendor_rfq_items`) and allocations must match the exact unit of the corresponding `rfq_item` (no automatic unit conversion).
- **Multi-HSN freight & commission allocation:** Shipment-level freight + insurance is allocated proportionally across lines by `line_goods_i / total_goods` (rounding-cent remainder assigned to the largest line so totals match exactly); a single quotation-wide `commission_pct` applies per line.
- **Cash-paid `actual_cost` & pending payables:** Aligned with 100%-paid order closure, `actual_cost` counts paid `VendorBill`, `FreightBill`, and `DutyBill` rows while unpaid `InvoiceReceived` bills display separately as "Pending Payables".
- **Deferred RBAC hook:** Phase 1 builds a `users.role` column (default `admin`) and a central `Authorizer` middleware hook so fine-grained RBAC plugs in cleanly once designed without refactoring routes or services.
- **Incoterm duty rule:** `DDP` always includes import duty in landed cost; non-duty-paid terms (`EXW`, `FOB`, `CFR`, `CIF`) carry a configurable `include_duty_in_quote` flag (default `true` so estimates stay transparent and snapshotted).
- **Classifier review threshold:** Configurable via env, defaulting to `0.85` confidence.
- **Auth token mechanics:** Argon2id password hashing; 15-min JWT access token + 7-day rotating SHA-256-hashed refresh token stored in Postgres; `httpOnly; SameSite=Lax` cookies (+ `Bearer` header support for tests).
- **Bootstrap admin & sample seed:** Env/CLI-gated seed command for local dev only (no hardcoded passwords in migrations).
- **Attachment limits:** Allowlist `pdf`, `png`, `jpg`/`jpeg`, `csv`, `xlsx`, `docx`; max `10 MB`; `StubVirusScanner` hook before writing UUID-keyed files to `LocalFsStorageClient`.
- **Reference numbering formats:** `RFQ-YYYY-NNNN`, `VQ-YYYY-NNNN`, `FQ-YYYY-NNNN`, `QT-YYYY-NNNN`, `ORD-YYYY-NNNN`, `OP-YYYY-NNNN`, `PO-V-YYYY-NNNN`, `PO-F-YYYY-NNNN`, `CI-YYYY-NNNN`, `INV-YYYY-NNNN`, `CN-YYYY-NNNN`.
- **Order/OP/PO/Shipment edge cases:** 1:1 `Order:OP` with 1:N `Shipments` per OP aggregated by `OpService`; `voided_at`/`void_reason` on POs when an Order is cancelled (keeping the diagram's PO states unchanged); `Sourcing → Cancelled`, `Approved → Draft`, `Selected → Quoted`, `Selected → QuoteExpired` added to cover real-world dead ends; post-lock changed-terms decline creates quotation version `N+1` while keeping unaffected vendor POs active.
- **Attachments & `proof_ref`:** `proof_ref` is mandatory non-empty text with optional uploaded files (`document_ids`), supported from Phase 1 onward. Ad-hoc RFQ items allow nullable `product_id` with opt-in catalog save on HSN confirm.
- **Tariffs & payments:** Optional `origin_country` wildcard lookup on `tariffs`; installment `payments` table (`CustomerReceipt | VendorBill | FreightBill | DutyBill`) with `fx_rate_to_usd` snapshotted per payment; immutable invoices with `CreditNote` (`CN-YYYY-NNNN`) or void+reissue for corrections.
- **Partner reply security (`US-07`):** Public webmail domains (`gmail.com`, `outlook.com`, `yahoo.com`, etc.) require exact email address match; corporate domains may match registered domain + thread/RFQ ref.
- **Content, notifications & scorecards:** Simple Markdown Content Pages (`Draft | Published`), per-user in-app notifications (+ optional stubbed email), and partner scorecards blending derived operational metrics with optional manual staff rating overrides (1.0–5.0).
- **Local Stub Simulator endpoints:** `/api/v1/dev/simulate/*` enabled strictly when `APP_ENV=local`.

### Left to the Builder
- Exact crate/npm patch versions (pick current stable, compatible releases at Phase 0).
- Frontend styling implementation (plain CSS variables matching prototype vs Tailwind CSS).
- Pagination mechanics (cursor vs offset+limit) and sort query-parameter syntax per list endpoint.
- Exact visual layout of generated PDF templates (quotations, POs, commercial invoices, packing lists, final invoices).
- Specific chart library choice (or lightweight SVG components mirroring the prototype).
- Exact local scheduler tick intervals (configurable via env vars).

---

## Appendix A: Inlined User Stories (`US-01`..`US-23` from `3_User_Connection (1).drawio`)

| ID | Story | Done when |
|---|---|---|
| US-01 | Customer: send an RFQ by form or email so I get a price *(admin manual + mail stub in scope; public form deferred)* | RFQ number created; duplicates ignored |
| US-02 | Admin: review and correct RFQ details so sourcing is accurate | Incoterm and HSN confirmed |
| US-03 | System: classify incoming mail to save typing | Low confidence goes to review |
| US-04 | Admin: keep customer records and terms | Linked to every RFQ |
| US-05 | Admin: choose who receives the vRFQ so only suitable partners quote | Each send logged once |
| US-06 | Admin: see Pending and Rejected replies so nothing is forgotten | Separate section; remind or replace |
| US-07 | Vendor or forwarder: reply by email and have it matched | Sender and thread checked |
| US-08 | Admin: enter a quote received outside email | Source and proof stored |
| US-09 | Admin: compare quotes and add commission and tax | Landed cost shown first |
| US-10 | Admin: send a versioned quotation PDF | Validity date; old versions kept |
| US-11 | Admin: send a revised quotation when the market changes | Client must confirm again |
| US-12 | Customer: revise or reject the quotation *(recorded by staff / email intake)* | Revise creates a new version |
| US-13 | Admin: record a confirmation received by phone or other means | Proof, user and time stored |
| US-14 | Admin: capture confirmation emails automatically | **Staff verify before lock** |
| US-15 | Admin: lock the order only after confirmation | Goods, amount, date, terms frozen |
| US-16 | Admin: approve vendor POs | Blocked without a confirmed order |
| US-17 | Admin: replace a vendor who declines a PO | Changed terms need reconfirmation |
| US-18 | Admin: update shipment status by hand | OP status follows |
| US-19 | Admin: log short or damaged delivery | Exception stays open until resolved |
| US-20 | System: sync forwarder tracking events | Events mapped to one status set |
| US-21 | Admin: issue commercial and final invoices | Separate types and numbering |
| US-22 | Admin: record receipts and bills | Actual vs quoted margin shown |
| US-23 | Admin: manage website content and users | Role-based access |

## Appendix B: 20-Step Process Flow & Prototype Seed Reference

**Process steps (`2_End_to_End_Process.drawio`):**
1. Submit RFQ → 2. Capture & classify (2a. Review queue if low confidence / manual) → 3. Review RFQ & confirm HSN → 4. Send vRFQ to vendors → 5. Vendor responds (Pending/Rejected loop) → 6. Send freight request → 7. Forwarder responds (Pending/Rejected loop) → 8. Compare & select → 9. Calculate landed cost (with FX) → 10. Add commission & tax, approve → 11. Send quotation version N (Revise → step 3 / Reject → closed / Expiry) → 12. Record confirmation (verify terms, validity, price) → 13. Lock order, create OP, draft vendor-wise POs → 14. Approve & release POs (Vendor decline → replace / reconfirm) → 15. Supply & collect goods → 16. Commercial invoice & packing list → 17. Ship & track (Delivery exception loop) → 18. Final invoice → 19. Receive invoice & pay → 20. Record money (receipts, bills, actual vs quoted margin) → Closed: completed.

**Seed HSN codes (from `atrivona-admin-prototype.html`):**
`10063020` Basmati Rice (2.5% / 5.0%), `09103020` Turmeric (0.0% / 5.0%), `09093129` Cumin Seeds (5.0% / 5.0%), `07122000` Dried Onions (8.0% / 0.0%), `08013220` Cashew Kernels (3.0% / 8.0%), `12074090` Sesame Seeds (4.0% / 10.0%), `07139090` Dried Pulses (6.5% / 0.0%), `08045020` Fresh Mangoes (4.5% / 7.0%).

**Prototype theme tokens:** `--bg: #F6F8FB`, `--surface: #FFFFFF`, `--border: #E4E9F2`, `--text: #1E293B`, `--muted: #64748B`, `--primary: #1E3A5F`, `--success: #16A34A`, `--warning: #D97706`, `--danger: #DC2626`, `--info: #2563EB`, `--purple: #7C3AED`.
