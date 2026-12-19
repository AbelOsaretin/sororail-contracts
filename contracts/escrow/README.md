# sororail-escrow

## Purpose

Escrow holds funds for one agreement per deployed instance. The depositor funds
it; the funds leave only by release to the beneficiary, refund to the depositor,
or an arbiter's split after a dispute. When an arbiter is provided at
initialization it must differ from both depositor and beneficiary; otherwise
`init` returns `EscrowArbiterNotNeutral` (27). Without an arbiter, the original
no-dispute behavior is preserved.

```text
Created ──fund──▶ Funded ──release──▶ Released
                    │
                    ├────refund────▶ Refunded
                    │
                    └───dispute────▶ Disputed ──resolve──▶ Resolved
```

Illegal transitions return typed errors; they never panic.

## Entry points

| Entry point | Caller | Effect |
| --- | --- | --- |
| `init` | depositor | Records the agreement and its `created_at` ledger timestamp. Requires depositor auth. Takes an optional `dispute_timeout`. |
| `fund` | depositor | Pulls `amount` of the token into the contract. Records `funded_at`. |
| `cancel` | depositor | Backs out of a `Created` escrow before funding. Ends in `Cancelled`, not `Refunded`. |
| `release` | depositor or arbiter | Pays the beneficiary. |
| `refund` | depositor (after deadline) or arbiter | Returns funds to the depositor. |
| `dispute` | depositor or beneficiary | Freezes a funded escrow. Needs an arbiter. Records `disputed_at`. |
| `resolve` | arbiter | Splits funds per `split_bps`. Only from `Disputed`. |
| `preview_resolve` | anyone | Read-only: the fee and both shares `resolve(split_bps)` would pay, from the same code. Only from `Disputed`. |
| `resolve_timeout` | depositor or beneficiary | Refunds the depositor once `dispute_timeout` has passed since `dispute`. Only from `Disputed`. |
| `extend_deadline` | depositor and beneficiary (both sign) | Moves the deadline of a funded escrow later, before it is reached. Emits `DeadlineExtended`. |
| `time_to_deadline` | anyone | Seconds until the deadline by the ledger clock; `0` once reached. |
| `dispute_unlocks_at` | anyone | While `Disputed`, the earliest time the depositor can be refunded without the arbiter (grace period or `dispute_timeout`, whichever is sooner); `None` otherwise. |
| `deadline_passed`, `is_refundable` | anyone | Read-only deadline/refund eligibility predicates; do not extend TTL. |
| `state`, `get`, `bump` | anyone | Reads the lifecycle state or agreement; `bump` extends TTL. |

`get` returns the full `Escrow` record. Besides the agreement terms and
`state`, it carries three ledger timestamps so indexers and UIs need not scan
events: `created_at` (set by `init`), `funded_at` (`None` until `fund`, and
for an escrow cancelled before funding) and `disputed_at` (`None` until
`dispute`). Once set, none of them changes, including after a terminal state.

`dispute_timeout` is optional and needs an arbiter. `Some(0)` is rejected. See
[SECURITY.md](../../SECURITY.md#optional-per-escrow-dispute-timeout) for the
trust trade-off.

After the deadline plus a seven-day grace period, anyone may call `refund` on a
still-disputed escrow so an unresponsive arbiter cannot lock funds forever.
See [SECURITY.md](../../SECURITY.md) for the rationale.

## Example flow

```text
1. client.init(&depositor, &beneficiary, &Some(arbiter), &token, &amount,
               &deadline, &Some(dispute_timeout))
2. client.fund() -> the contract pulls the amount from the depositor.
3. Happy path: client.release(&depositor) pays the beneficiary.
   Alternative: client.dispute(&beneficiary) freezes the funds, then
   client.resolve(&arbiter, &split_bps) splits them.
   Recovery: after the deadline, client.refund(&depositor) returns the full
   amount (after the grace period, any caller may be passed as `caller`).
```

Full CLI commands are in
[docs/CONTRACT_INVOKE.md](../../docs/CONTRACT_INVOKE.md), and the token movement
diagram is in [docs/fund-flows.md](../../docs/fund-flows.md).

## Errors

Failures use the shared `Error` enum in
[contracts/common/src/errors.rs](../common/src/errors.rs), re-exported as
`sororail_escrow::Error`. Escrow owns codes 20–39; the canonical table is
[docs/ERRORS.md](../../docs/ERRORS.md).

| Variant | Raised by |
| --- | --- |
| `AlreadyInitialized` | `init` on an initialized instance |
| `NotInitialized` | any entry point before `init` |
| `Unauthorized` | a caller outside the permitted set |
| `InvalidAmount` | `init` with a non-positive amount |
| `InvalidTimeRange` | `init` with a deadline at or before now |
| `InvalidBasisPoints` | `resolve` with `split_bps > 10000` |
| `Overflow` | `resolve` on an amount too large to scale by `split_bps` in `i128` |
| `DeadlineNotReached` | depositor `refund` before the deadline; `refund` of a disputed escrow inside its grace period |
| `DeadlinePassed` | `fund` at or after the deadline |
| `EscrowNotFundable` | `fund` when not in `Created` |
| `EscrowNotFunded` | `release`/`refund`/`dispute` when not in `Funded` |
| `EscrowClosed` | any transition from a terminal state |
| `EscrowNoArbiter` | `dispute` with no arbiter configured |
| `EscrowNotDisputed` | `resolve` when not in `Disputed` |
| `EscrowAlreadyDisputed` | `dispute` when already disputed |
| `EscrowNotCancellable` | `cancel` when not in `Created` |
| `EscrowArbiterNotNeutral` | `init` when the arbiter is either escrow party |
| `EscrowNoDisputeTimeout` | `resolve_timeout` when `init` set no `dispute_timeout` |
| `EscrowDisputeTimeoutNotReached` | `resolve_timeout` before `disputed_at + dispute_timeout` |
| `InvalidDuration` | `init` with `dispute_timeout = Some(0)` |
| `DeadlinePassed` | `extend_deadline` at or after the current deadline |

