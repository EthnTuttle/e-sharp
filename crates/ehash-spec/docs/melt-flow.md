# Melt Flow

Melting converts ehash tokens into sats via Lightning Network payments. The
`EhashMeltPayment` processor implements the CDK `MintPayment` trait, bridging
the Cashu melt protocol with ehash's keyset lifecycle and an embedded LDK node.

## Prerequisites

Before a melt can succeed, all of the following must hold:

- The target keyset is in the **Melting** state (transitioned after a payout
  event funds the keyset).
- The melt window has not expired (`current_height <= entered_at_height + melting_expiry_blocks`).
- The mint's embedded LDK Lightning node is running with at least one open
  channel (required for bolt11 payouts; internal swaps do not need LN).
- The user holds ehash tokens issued under the target keyset and has a BOLT11
  invoice denominated in the correct sat amount.
- The melt quote's `unit` is the keyset's own unit: `ehash-t{i}` for a tranche
  keyset, `ehash` for a legacy keyset. Each keyset melts only in its unit, at its
  own ratio and against its own slice of the payout.

## Sequence Diagram

```text
Wallet                         Mint (CDK)              EhashMeltPayment         KeysetManager        LDK Node
  |                               |                          |                       |                  |
  |-- POST /v1/melt/quote ------->|                          |                       |                  |
  |                               |-- get_payment_quote() -->|                       |                  |
  |                               |                          |-- get_melt_info() --->|                  |
  |                               |                          |<-- MeltInfo ----------|                  |
  |                               |                          |                       |                  |
  |                               |                          |-- [validate state, ratio, min, max, expiry]
  |                               |                          |                       |                  |
  |                               |                          |-- get_payment_quote() ----------------->|
  |                               |                          |<-- fee estimate -------------------------|
  |                               |                          |                       |                  |
  |                               |<-- PaymentQuoteResponse -|                       |                  |
  |<-- MeltQuoteResponse ---------|                          |                       |                  |
  |                               |                          |                       |                  |
  |-- POST /v1/melt (proofs) ---->|                          |                       |                  |
  |                               |-- make_payment() ------->|                       |                  |
  |                               |                          |-- [re-validate all] --|                  |
  |                               |                          |                       |                  |
  |                               |                          |-- make_payment(bolt11) ---------------->|
  |                               |                          |<-- LN payment success ------------------|
  |                               |                          |                       |                  |
  |                               |                          |-- record_redemption() >|                  |
  |                               |                          |<-- ok ----------------|                  |
  |                               |                          |                       |                  |
  |                               |<-- MakePaymentResponse --|                       |                  |
  |<-- MeltResponse (paid) -------|                          |                       |                  |
```

## Melt Quote Flow (`get_payment_quote`)

The quote phase validates feasibility and returns the ehash cost without
executing any payment.

1. **Parse request** -- Extract `keyset_id`, `ehash_amount`, and optional
   `bolt11` from the CDK `Custom` payment options. The request field is a JSON
   object (see Request Format below).

2. **Validate keyset state** -- Call `KeysetLifecycleManager::get_melt_info()`.
   Returns `None` if the keyset is not in Melting state, which is an error.

3. **Calculate sat output** --
   `sat_amount = (ehash_amount as f64 * ehash_to_sat_ratio) as u64`

4. **Validate minimum** -- `sat_amount >= min_melt_sats`. Protects against dust
   outputs and uneconomical LN payments.

5. **Validate liquidity** -- `sat_amount <= remaining_sats`. The remaining pool
   is `available_sats - paid_out_sats`.

6. **Validate expiry** -- `now <= expires_at`. The melt window is bounded by
   `melting_expiry_blocks` from keyset entry into Melting.

7. **Estimate LN fee** -- If a `bolt11` invoice is provided and an LN backend
   exists, delegate to `CdkLdkNode::get_payment_quote()` with `Bolt11` options
   to get a routing fee estimate. On failure, default to 0.

8. **Return quote** -- The response carries `amount = ehash_amount` and
   `fee = 0` (both in ehash units). LN routing fees are absorbed by the
   ehash-to-sat ratio, not charged as additional token fee. CDK enforces
   `inputs == amount + fee_reserve + change` in ehash units, so the fee field
   must remain 0.

## Melt Execution Flow (`make_payment`)

Execution burns the ehash proofs and delivers sats to the user.

1. **Re-validate all constraints** -- Keyset state, minimum, liquidity, and
   expiry are checked again at execution time (state may have changed since the
   quote was issued). Every input proof must be on the quoted keyset, and the
   inputs must add up to exactly `ehash_amount`: no NUT-08 change, which would
   be signed on the Active keyset and bypass the swap guard.

2. **Branch: bolt11 provided AND LN backend available** --
   - Parse and validate the BOLT11 invoice.
   - Verify the invoice amount matches the calculated `sat_amount` (amountless
     invoices are permitted).
   - Pay via LDK with `max_fee = sat_amount / 100` (1% ceiling) and a 60-second
     timeout.
   - **Only after successful payment**: call
     `KeysetLifecycleManager::record_redemption(keyset_id, ehash_amount, sat_amount)`.
   - Return `MakePaymentResponse` with `total_spent = ehash_amount` in ehash
     units, plus the LN payment proof.

3. **Branch: no bolt11** -- Internal swap (record redemption immediately since
   no external payment is needed). Returns status `Paid` with a composite
   lookup ID of `keyset_id:ehash_amount`.

4. **Branch: bolt11 provided but no LN backend** -- Error. The mint cannot
   fulfill an invoice-based melt without a Lightning node.

## Atomicity Guarantee

The payment-before-record ordering is critical:

- LN payment is attempted **first**.
- `record_redemption` is called **only after** the LN payment succeeds.
- If the LN payment fails (timeout, no route, insufficient balance), **no state
  change occurs** -- the keyset's `paid_out_sats` and `redeemed_ehash` remain
  unchanged.
- The user's proofs are returned (CDK handles proof restoration on payment
  failure).

This prevents the inconsistent state where liquidity is decremented but the
user never received sats.

## Request Format

The CDK `Custom` payment options carry a JSON object in the `request` field:

```json
{
  "keyset_id": "00abc123def456",
  "ehash_amount": 50000,
  "bolt11": "lnbc500n1pj..."
}
```

| Field          | Type   | Required | Description                            |
|----------------|--------|----------|----------------------------------------|
| `keyset_id`    | string | yes      | Target keyset (must be Melting)        |
| `ehash_amount` | u64    | yes      | Number of ehash tokens to burn         |
| `bolt11`       | string | no       | BOLT11 invoice to pay (omit for swap)  |

A legacy fallback also supports plain `keyset_id` in the request field with
`ehash_amount` and `bolt11` in `extra_json`, but new clients should use the
JSON request format exclusively.

## Error Cases

| Condition                        | Error message                                     |
|----------------------------------|---------------------------------------------------|
| Keyset not in Melting state      | "Keyset {id} is not in Melting state"             |
| Quote unit is not the keyset's   | "keyset {id} is in unit {u}, not the quote unit {q}" |
| Input on an Expired keyset       | CDK `ExpiredKeyset` (refused at proof verification) |
| Below minimum melt               | "Melt output N sats below minimum M sats"        |
| Exceeds remaining liquidity      | "Melt output N sats exceeds remaining M sats"    |
| Melt window expired              | "Keyset {id} melt window has expired"            |
| Invalid BOLT11 invoice           | "Invalid bolt11 invoice: {parse_error}"           |
| Invoice amount mismatch          | "Invoice amount N sats doesn't match expected M"  |
| LN payment failure               | "LN payment failed: {reason}"                    |
| No LN backend configured         | "Lightning backend not available for melt payout" |
| Keyset manager not initialized   | "keyset manager not initialized"                  |

## BOLT12 Offer

The mint exposes a reusable BOLT12 offer (`lno1...`) for receiving liquidity.
This offer is created at startup via `create_bolt12_offer()` on the embedded
LDK node and is variable-amount with no expiry.

Any incoming BOLT12 payment to this offer triggers:

1. Keyset rotation (the active keyset of every tranche unit transitions toward
   Melting, and each unit gets a new active keyset).
2. Calculation of each claimant's `ehash_to_sat_ratio`: the received sats (less
   the fee) are split over the claimants' signed supply at their tranche weights.
3. Immediate availability of the melt window for token holders.

The offer is exposed at `GET /v1/info/bolt12` for wallets and funding sources
to discover.

## HTTP Endpoints

| Method | Path                              | Description                          |
|--------|-----------------------------------|--------------------------------------|
| GET    | `/v1/keysets/lifecycle`           | List all keysets with lifecycle state |
| GET    | `/v1/keysets/lifecycle/{id}`      | Detailed state for one keyset        |
| POST   | `/v1/keysets/melt/preview`        | Preview melt without executing       |
| POST   | `/v1/melt/quote`                  | CDK standard melt quote endpoint     |
| POST   | `/v1/melt`                        | CDK standard melt execution endpoint |
| GET    | `/v1/info/bolt12`                 | Get the mint's BOLT12 funding offer  |
