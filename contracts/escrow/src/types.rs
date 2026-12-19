use soroban_sdk::{contracttype, Address, BytesN};

/// The escrow lifecycle.
///
/// ```text
/// Created ──cancel──▶ Cancelled
///    │
///    └──fund──▶ Funded ──release──▶ Released
///                     │
///                     ├────refund────▶ Refunded
///                     │
///                     └───dispute────▶ Disputed ──resolve──▶ Resolved
/// ```
///
/// `Released`, `Refunded`, `Resolved` and `Cancelled` are terminal. Every
/// other transition is illegal and returns an error rather than panicking.
///
/// Escrow is the only contract with an explicit state enum because it is the
/// only one whose lifecycle branches: `Funded` has three exits and `Disputed`
/// is a second non-terminal state. The binary lifecycles in `stream`,
/// `vesting` and `recurring` use an optional timestamp or flag instead. See
/// "Lifecycle modeling" in SPEC.md for when to choose which.
///
/// Discriminants are part of the ABI; do not renumber them.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    /// Configured, but the depositor has not transferred the funds yet.
    ///
    /// Reachable only from `init`. Transitions to `Funded` via `fund`, or to
    /// `Cancelled` via `cancel` (the depositor backing out before funding).
    Created = 0,
    /// Holding the funds, awaiting release, refund or dispute.
    ///
    /// Reached from `Created` via `fund`. Transitions to `Released` via
    /// `release`, to `Refunded` via `refund`, or to `Disputed` via `dispute`
    /// (only when an arbiter is configured).
    Funded = 1,
    /// Paid out to the beneficiary. Terminal.
    ///
    /// Reached from `Funded` via `release`.
    Released = 2,
    /// Returned to the depositor. Terminal.
    ///
    /// Reached from `Funded` via `refund`, or from `Disputed` via `refund`
    /// (arbiter grace-period recovery) or `resolve_timeout`. Funds were held
    /// and went back to the depositor.
    Refunded = 3,
    /// Frozen pending an arbiter decision.
    ///
    /// Reached from `Funded` via `dispute`. Transitions to `Resolved` via
    /// `resolve`, or to `Refunded` via `refund` once the dispute grace
    /// period has elapsed with no arbiter action.
    Disputed = 4,
    /// Split between the parties by the arbiter. Terminal.
    ///
    /// Reached from `Disputed` via `resolve`.
    Resolved = 5,
    /// Backed out by the depositor before funding. Terminal.
    ///
    /// Reached from `Created` via `cancel`. Nothing was ever held, which
    /// distinguishes it from `Refunded`. Appended last so existing
    /// discriminants keep their values.
    Cancelled = 6,
}

impl State {
    /// Whether no further transition is possible.
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            State::Released | State::Refunded | State::Resolved | State::Cancelled
        )
    }
}

/// The full escrow agreement. One per deployed contract instance.
///
/// # The conservation invariant
///
/// The contract holds `amount` only while `state` is `Funded` or `Disputed`,
/// and pays exactly that amount out exactly once, to {beneficiary, depositor}:
///
/// ```text
/// paid_to_beneficiary + paid_to_depositor == amount
/// ```
///
/// `release` pays all of it to the beneficiary, `refund` pays all of it to the
/// depositor, and `resolve` splits it between the two, deriving the depositor's
/// share by subtraction so the parts always sum to `amount` with no rounding
/// leakage. `cancel` only applies in `Created`, before anything is held. After
/// a terminal state the contract holds nothing for this escrow.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Escrow {
    /// Funds this escrow and receives a refund.
    pub depositor: Address,
    /// Receives the funds on release.
    pub beneficiary: Address,
    /// May release, refund at any time, and resolve disputes. Optional --
    /// without one, `dispute` and `resolve` are unavailable.
    pub arbiter: Option<Address>,
    /// The token being escrowed.
    pub token: Address,
    /// The amount held, in the token's smallest unit.
    pub amount: i128,
    /// Ledger timestamp after which the depositor may unilaterally refund.
    pub deadline: u64,
    /// Seconds after `disputed_at` before either party may call
    /// `resolve_timeout` to refund the depositor. `None` disables that path,
    /// leaving the arbiter (and the grace-period refund) as the only ways out
    /// of a dispute. Only meaningful when `arbiter` is `Some`.
    pub dispute_timeout: Option<u64>,
    /// Optional off-chain order or reference identifier.
    pub reference: Option<BytesN<32>>,
    /// Arbiter fee in basis points, applied when resolving a dispute.
    pub arbiter_fee_bps: u32,
    /// Ledger timestamp at which the escrow entered `Disputed`. `None` until
    /// `dispute` runs.
    pub disputed_at: Option<u64>,
    /// Ledger timestamp at which `init` recorded the agreement. Never changes.
    pub created_at: u64,
    /// Ledger timestamp at which `fund` pulled the tokens in. `None` until
    /// `fund` runs, and stays `None` for an escrow cancelled before funding.
    /// Kept after a terminal state so indexers can still see when it was funded.
    pub funded_at: Option<u64>,
    /// Current lifecycle position.
    pub state: State,
}

/// The fields a card UI needs, read in one call (#626).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowSummary {
    /// The current lifecycle position.
    pub state: State,
    /// Ledger timestamp after which the depositor may unilaterally refund.
    pub deadline: u64,
    /// Ledger time at which `resolve_timeout` opens for a `Disputed` escrow
    /// with a dispute timeout. `None` in every other case.
    pub unlocks_at: Option<u64>,
}

/// The payout `resolve` would make for a given split, as returned by
/// `preview_resolve`. The three amounts always sum to the escrowed amount.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolvePreview {
    /// Arbiter fee, paid first.
    pub fee: i128,
    /// Share paid to the beneficiary.
    pub to_beneficiary: i128,
    /// Share paid to the depositor.
    pub to_depositor: i128,
}
