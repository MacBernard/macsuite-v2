# MacSuite v2 - Phase 1 Audit Documents

Produced under the Master Software Engineering Directive (Dec 14, 2026). These are living
documents: they are updated as features are implemented, defects are found and decisions land.

| Document | Contents |
|---|---|
| 01-original-feature-inventory.md | What MacSuite v1 does, from the source materials |
| 02-v2-implementation-inventory.md | What v2 currently is, with verification evidence |
| 03-feature-traceability-matrix.md | Every original feature mapped to its v2 status |
| 04-database-schema-review.md | Tables, constraints, migrations, integrity findings |
| 05-critical-defect-register.md | Known defects, severity, status, regression tests owed |
| 06-ui-ux-improvement-plan.md | Design system and screen-level improvement plan |
| 07-implementation-roadmap.md | Ordered build stages with verification gates |
| 08-unresolved-questions.md | Open questions for the product owner (Benedict) |

Status vocabulary (Phase 1 directive): Implemented and verified / Implemented but defective /
Partially implemented / Missing / Replaced by an approved alternative / Awaiting clarification.

Evidence conventions: CI = GitHub Actions run on MacBernard/macsuite-v2 (frontend build +
Rust unit tests); SHOT = screenshot harness verification; LIVE = verified on Benedict's
installed build with his populated database; CODE = read in source this cycle.
