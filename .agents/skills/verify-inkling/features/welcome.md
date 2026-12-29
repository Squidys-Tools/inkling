# Welcome and samples

First-run onboarding offers Try the sample library or Start with an empty library. The sample choice enters Everything populated with demo cards. The empty choice enters Everything and opens Capture on the Note tab. Starter sample items in a real library can trigger a samples banner, which can be dismissed or used to remove only sample items.

## User path

- Route Onboarding shows `onboarding-demo-btn` and `onboarding-empty-btn`.
- Samples banner controls are `samples-dismiss-btn` and `samples-remove-btn`.

## Prove it live

Use fixture `empty` and `qa_navigate` to `onboarding` as setup because first-run routing is host-owned.

1. Inspect onboarding, mascot, copy, and both buttons. Snapshot and audit.
2. Click `onboarding-demo-btn`; inspect route Everything and demo cards visible. Record whether SQLite counts changed. Current scenario proof is visual/interactive entry, not a persistence proof.
3. In a fresh empty session, click `onboarding-empty-btn`; inspect route Everything and Capture(Note).
4. For sample removal, use the Rust scenario below. If driving manually, seed proof is required because ordinary interactive demo rows may not carry `sample: true` after SQLite round-trip.

## Automated coverage

- `inkling-qa run`: `first_run_onboarding` covers onboarding layout and sample-library entry.
- `inkling-qa run`: `samples_banner_and_removal` seeds real `sample: true` SQLite rows, proves banner detection, removal, and preservation of a non-sample row after reload.
- Static scene `onboarding` covers visual presentation.

## Left out

Whether choosing the onboarding sample library should persist those demo rows is a product question. Do not claim persistence unless a SQLite-backed test proves it. First-run OS launch state and migration onboarding are host integration.
