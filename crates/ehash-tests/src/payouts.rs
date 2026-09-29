//! Payout ledger checks for the dev-stack e2e tests.
//!
//! The mint logs every payout it distributes (`distribute_payout_locked`),
//! as text or JSON lines. [`read_payout_ledger`] turns them into [`PayoutRecord`]s and
//! [`assert_payout_ledger`] checks that no sat is lost or paid twice across
//! the sequence: each pool is the payout after fees plus the previous
//! payout's carry-over, and what a pool does not allocate is carried into the
//! next one. [`payout_groups`] reads the same payouts back from the lifecycle
//! API, one group of Melting keysets per payout.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use ehash_cli::{KeysetLifecycleInfo, MintClient};
use ehash_dev::env::DevEnvironment;
use tokio::time::sleep;
use tracing::{debug, info};

use crate::helpers::{payout_basis, start_mujina_cpu};

const DISTRIBUTING: &str = "Distributing payout across keysets";
const CARRYING: &str = "Carrying unallocated payout sats to the next payout";
const NO_CLAIMANTS: &str = "No claimants for payout — carrying the pool to the next payout";
const SKIPPED: &str = "Skipping claimant that cannot enter Melting";

/// One payout as the mint logged it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PayoutRecord {
    /// The coinbase (or LN amount) before fees.
    pub payout_sats: u64,
    /// Carry-over from earlier payouts added to this pool. `None` for a
    /// payout with no claimants, whose log line does not report it.
    pub carry_in: Option<u64>,
    /// `payout_sats` after fees plus `carry_in`.
    pub pool_sats: u64,
    /// Keysets that shared the pool.
    pub claimants: u64,
    /// Total signed supply of the claimants.
    pub pool_ehash: u64,
    /// Sum of the slices written.
    pub allocated_sats: u64,
    /// Sats carried to the next payout.
    pub carried_out: u64,
    /// Claimants that could not enter Melting.
    pub skipped: u64,
}

type Fields = std::collections::HashMap<String, u64>;

fn field_u64(fields: &Fields, name: &str) -> Result<u64> {
    fields
        .get(name)
        .copied()
        .with_context(|| format!("payout log line has no numeric `{name}`: {fields:?}"))
}

/// Remove ANSI escape sequences (the mint's text log may be colored).
fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// The payout message a log line carries and its numeric fields.
///
/// Handles both of the mint's log formats: text (`message key=value ...`,
/// the default) and JSON (`--log-json`).
fn payout_line(line: &str) -> Option<(&'static str, Fields)> {
    const MESSAGES: [&str; 4] = [DISTRIBUTING, CARRYING, NO_CLAIMANTS, SKIPPED];
    if let Some(json_start) = line.find('{') {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&line[json_start..]) {
            let fields = value.get("fields")?.as_object()?;
            let message = fields.get("message")?.as_str()?;
            let message = MESSAGES.into_iter().find(|m| *m == message)?;
            let numbers = fields
                .iter()
                .filter_map(|(k, v)| v.as_u64().map(|n| (k.clone(), n)))
                .collect();
            return Some((message, numbers));
        }
    }
    let line = strip_ansi(line);
    let (message, rest) = MESSAGES
        .into_iter()
        .find_map(|m| line.find(m).map(|at| (m, &line[at + m.len()..])))?;
    let numbers = rest
        .split_whitespace()
        .filter_map(|token| {
            let (k, v) = token.split_once('=')?;
            Some((k.to_string(), v.parse::<u64>().ok()?))
        })
        .collect();
    Some((message, numbers))
}

/// Parse the payouts in the mint's log, from byte `offset` on.
pub fn parse_payout_ledger(content: &str, offset: usize) -> Result<Vec<PayoutRecord>> {
    let start = (offset.min(content.len())..=content.len())
        .find(|&i| content.is_char_boundary(i))
        .unwrap_or(content.len());
    let mut records: Vec<PayoutRecord> = Vec::new();
    for line in content[start..].lines() {
        let Some((message, fields)) = payout_line(line) else {
            continue;
        };
        match message {
            DISTRIBUTING => records.push(PayoutRecord {
                payout_sats: field_u64(&fields, "payout_sats")?,
                carry_in: Some(field_u64(&fields, "carry_in")?),
                pool_sats: field_u64(&fields, "pool_sats")?,
                claimants: field_u64(&fields, "claimants")?,
                pool_ehash: field_u64(&fields, "pool_ehash")?,
                allocated_sats: field_u64(&fields, "allocated_sats")?,
                carried_out: 0,
                skipped: 0,
            }),
            NO_CLAIMANTS => {
                let pool_sats = field_u64(&fields, "pool_sats")?;
                records.push(PayoutRecord {
                    payout_sats: field_u64(&fields, "payout_sats")?,
                    carry_in: None,
                    pool_sats,
                    carried_out: pool_sats,
                    ..Default::default()
                });
            }
            CARRYING => {
                let last = records
                    .last_mut()
                    .context("carry-over logged before any payout")?;
                last.carried_out = field_u64(&fields, "unallocated_sats")?;
            }
            SKIPPED => {
                let last = records
                    .last_mut()
                    .context("skipped claimant logged before any payout")?;
                last.skipped += 1;
            }
            _ => {}
        }
    }
    Ok(records)
}

/// Read the payouts from the mint log at `mint_log`, from byte `offset` on.
pub async fn read_payout_ledger(mint_log: &Path, offset: u64) -> Result<Vec<PayoutRecord>> {
    let content = tokio::fs::read_to_string(mint_log)
        .await
        .with_context(|| format!("Failed to read {}", mint_log.display()))?;
    parse_payout_ledger(&content, offset as usize)
}

/// Check that a mint's full payout sequence loses and duplicates nothing.
///
/// - The first payout starts with no carry-over (a fresh mint).
/// - Each payout's carry-in is exactly what the previous one carried out.
/// - Each pool is its carry-in plus at most the payout itself (the fee is
///   taken from the payout only).
/// - Each pool is split into slices plus a carry-over, nothing else.
/// - A pool with signed supply allocates all of it except the floor-rounding
///   remainder (under one sat per claimant), so carried sats are paid out by
///   the next payout that has supply to pay.
/// - No claimant was skipped.
pub fn assert_payout_ledger(records: &[PayoutRecord]) -> Result<()> {
    let mut prev_carry = 0u64;
    for (i, r) in records.iter().enumerate() {
        anyhow::ensure!(r.skipped == 0, "payout {i} skipped a claimant: {r:?}");
        if let Some(carry_in) = r.carry_in {
            anyhow::ensure!(
                carry_in == prev_carry,
                "payout {i} took carry-over {carry_in}, the previous payout left {prev_carry}: {r:?}"
            );
            anyhow::ensure!(
                r.pool_sats >= carry_in && r.pool_sats - carry_in <= r.payout_sats,
                "payout {i} pool is not payout-after-fee plus carry-over: {r:?}"
            );
        }
        anyhow::ensure!(
            r.allocated_sats + r.carried_out == r.pool_sats,
            "payout {i} slices plus carry-over do not add up to the pool: {r:?}"
        );
        if r.pool_ehash > 0 {
            anyhow::ensure!(
                r.carried_out < r.claimants,
                "payout {i} has supply but carried more than rounding: {r:?}"
            );
        }
        prev_carry = r.carried_out;
    }
    Ok(())
}

/// Melting keysets grouped by the payout that paid them.
///
/// Every claimant of a payout lists the others in `bucketed_keysets`, so a
/// payout's group is a keyset plus its bucketed peers. The groups must
/// partition the Melting keysets: a keyset in two groups would have been
/// paid twice. Each group is sorted by keyset id.
pub fn payout_groups(lifecycle: &[KeysetLifecycleInfo]) -> Result<Vec<Vec<KeysetLifecycleInfo>>> {
    let melting: Vec<&KeysetLifecycleInfo> =
        lifecycle.iter().filter(|k| k.state == "melting").collect();
    let group_of = |k: &KeysetLifecycleInfo| -> Result<BTreeSet<String>> {
        let info = k
            .melt_info
            .as_ref()
            .with_context(|| format!("melting keyset {} has no melt_info", k.keyset_id))?;
        let mut group: BTreeSet<String> = info.bucketed_keysets.iter().cloned().collect();
        anyhow::ensure!(
            group.len() == info.bucketed_keysets.len(),
            "keyset {} lists a peer twice: {:?}",
            k.keyset_id,
            info.bucketed_keysets
        );
        anyhow::ensure!(
            group.insert(k.keyset_id.clone()),
            "keyset {} lists itself as a peer",
            k.keyset_id
        );
        Ok(group)
    };

    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut groups = Vec::new();
    for k in &melting {
        if seen.contains(&k.keyset_id) {
            continue;
        }
        let group = group_of(k)?;
        let mut members = Vec::with_capacity(group.len());
        for id in &group {
            let member = melting
                .iter()
                .find(|m| &m.keyset_id == id)
                .with_context(|| format!("peer {id} of {} is not melting", k.keyset_id))?;
            anyhow::ensure!(
                group_of(member)? == group,
                "keysets {} and {id} disagree on their payout group",
                k.keyset_id
            );
            anyhow::ensure!(seen.insert(id.clone()), "keyset {id} is in two payouts");
            members.push((*member).clone());
        }
        groups.push(members);
    }
    Ok(groups)
}

/// A claimant's slice.
pub fn slice(k: &KeysetLifecycleInfo) -> u64 {
    k.melt_info.as_ref().map_or(0, |m| m.available_sats)
}

/// Check each payout group against the signed-supply basis: a claimant has a
/// slice exactly when it holds supply.
pub fn assert_slices_follow_supply(groups: &[Vec<KeysetLifecycleInfo>]) -> Result<()> {
    for group in groups {
        for k in group {
            anyhow::ensure!(
                (slice(k) > 0) == (payout_basis(k) > 0),
                "claimant {} slice {} vs signed supply {}",
                k.keyset_id,
                slice(k),
                payout_basis(k)
            );
        }
    }
    Ok(())
}

/// Tie the lifecycle API to the logged ledger: one group per payout with
/// claimants, as many Melting keysets as claimants, and the same total of
/// slices.
pub fn assert_groups_match_ledger(
    groups: &[Vec<KeysetLifecycleInfo>],
    records: &[PayoutRecord],
) -> Result<()> {
    let paid: Vec<&PayoutRecord> = records.iter().filter(|r| r.claimants > 0).collect();
    anyhow::ensure!(
        groups.len() == paid.len(),
        "{} payout groups in the lifecycle API, {} payouts in the mint log",
        groups.len(),
        paid.len()
    );
    let members: u64 = groups.iter().map(|g| g.len() as u64).sum();
    let claimants: u64 = paid.iter().map(|r| r.claimants).sum();
    anyhow::ensure!(
        members == claimants,
        "{members} melting keysets, {claimants} claimants logged"
    );
    let backed: u64 = groups.iter().flatten().map(slice).sum();
    let allocated: u64 = paid.iter().map(|r| r.allocated_sats).sum();
    anyhow::ensure!(
        backed == allocated,
        "melting keysets back {backed} sats, the mint logged {allocated} allocated"
    );
    Ok(())
}

/// Ids of every keyset that has left Active.
pub async fn non_active_keysets(mint_url: &str) -> Result<BTreeSet<String>> {
    Ok(lifecycle(mint_url)
        .await?
        .into_iter()
        .filter(|k| k.state != "active")
        .map(|k| k.keyset_id)
        .collect())
}

/// The mint's keyset lifecycle.
pub async fn lifecycle(mint_url: &str) -> Result<Vec<KeysetLifecycleInfo>> {
    MintClient::new(mint_url)
        .get_keysets_lifecycle()
        .await
        .map_err(|e| anyhow::anyhow!("Failed to query lifecycle: {}", e))
}

/// Mine with a fresh CPU miner until some keyset matches `pred`, then stop it.
///
/// On regtest nearly every share is a block, so a running miner keeps finding
/// blocks. Stopping it as soon as the wanted block is seen keeps the set of
/// found blocks (and so of payouts) under the test's control. A kickstart
/// block is generated every 10s so a newly authorized miner gets a
/// `mining.notify`. Returns the matching keyset.
pub async fn mine_until(
    env: &DevEnvironment,
    hpub: &str,
    worker: &str,
    what: &str,
    timeout: Duration,
    pred: impl Fn(&KeysetLifecycleInfo) -> bool,
) -> Result<KeysetLifecycleInfo> {
    let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
    let mut miner = start_mujina_cpu(env.config(), hpub, worker).await?;
    sleep(Duration::from_secs(3)).await;

    let start = std::time::Instant::now();
    let mut last_kick: Option<std::time::Instant> = None;
    let found = loop {
        if last_kick.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            if let Err(e) = env.generate_blocks(1).await {
                miner.kill().await.ok();
                return Err(e);
            }
            last_kick = Some(std::time::Instant::now());
        }
        match lifecycle(&mint_url).await {
            Ok(keysets) => {
                if let Some(k) = keysets
                    .into_iter()
                    .filter(|k| pred(k))
                    .max_by_key(payout_basis)
                {
                    break Ok(k);
                }
            }
            Err(e) => debug!(error = %e, "lifecycle query failed, retrying"),
        }
        if start.elapsed() >= timeout {
            break Err(anyhow::anyhow!("Timeout mining until {what}"));
        }
        sleep(Duration::from_millis(500)).await;
    };
    miner.kill().await.ok();
    // Let block-found reports already in flight land before the caller looks.
    sleep(Duration::from_secs(2)).await;
    let found = found?;
    info!(keyset_id = %found.keyset_id, state = %found.state, what, "Mined until");
    Ok(found)
}

/// Generate blocks until no keyset is left Calculating or Orphaned, i.e.
/// every found block has matured and been paid (or was orphaned and bucketed
/// into a payout).
///
/// Generates `blocks` first, then 10 more whenever the mint has not settled
/// within 20s: after a reorg the mint's recorded tip can sit above the new
/// chain for a while, so the exact count needed is not known up front.
pub async fn mature_all(env: &DevEnvironment, blocks: u32, timeout: Duration) -> Result<()> {
    let mint_url = format!("http://127.0.0.1:{}", env.config().ehash_mint.http_port);
    let start = std::time::Instant::now();
    let mut batch = blocks;
    loop {
        // One at a time with a gap, so the mint sees the tips advance rather
        // than one JDC-throttled jump.
        for _ in 0..batch {
            env.generate_blocks(1).await?;
            sleep(Duration::from_millis(100)).await;
        }
        let settle = std::time::Instant::now();
        loop {
            let pending: Vec<String> = lifecycle(&mint_url)
                .await?
                .into_iter()
                .filter(|k| k.state == "calculating" || k.state == "orphaned")
                .map(|k| format!("{}:{}", k.keyset_id, k.state))
                .collect();
            if pending.is_empty() {
                return Ok(());
            }
            if start.elapsed() >= timeout {
                anyhow::bail!("keysets still waiting for a payout: {pending:?}");
            }
            if settle.elapsed() >= Duration::from_secs(20) {
                info!(?pending, "Payouts not settled yet, generating more blocks");
                break;
            }
            sleep(Duration::from_secs(1)).await;
        }
        batch = 10;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(fields: serde_json::Value) -> String {
        format!(
            "{}\n",
            serde_json::json!({"timestamp": "t", "level": "INFO", "fields": fields})
        )
    }

    fn distributing(
        payout: u64,
        carry_in: u64,
        pool: u64,
        claimants: u64,
        ehash: u64,
        alloc: u64,
    ) -> String {
        line(serde_json::json!({
            "message": DISTRIBUTING, "payout_sats": payout, "carry_in": carry_in,
            "pool_sats": pool, "claimants": claimants, "pool_ehash": ehash,
            "allocated_sats": alloc,
        }))
    }

    fn carrying(sats: u64) -> String {
        line(serde_json::json!({"message": CARRYING, "unallocated_sats": sats}))
    }

    #[test]
    fn ledger_chains_carry_over_into_the_next_supply_payout() {
        // A zero-supply payout carries its pool; the next one pays it out.
        let log = [
            distributing(1000, 0, 980, 2, 0, 0),
            carrying(980),
            line(serde_json::json!({"message": "unrelated"})),
            distributing(1000, 980, 1960, 2, 500, 1959),
            carrying(1),
        ]
        .concat();
        let records = parse_payout_ledger(&log, 0).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].carried_out, 980);
        assert_eq!(records[1].carry_in, Some(980));
        assert_payout_ledger(&records).unwrap();
    }

    #[test]
    fn ledger_parses_the_colored_text_log() {
        let log = "2026-09-29T01:31:20.1Z \u{1b}[32m INFO\u{1b}[0m \u{1b}[2mehash_mint::keyset::manager\u{1b}[0m\u{1b}[2m:\u{1b}[0m Distributing payout across keysets \u{1b}[3mpayout_sats\u{1b}[0m\u{1b}[2m=\u{1b}[0m5000000000 \u{1b}[3mcarry_in\u{1b}[0m\u{1b}[2m=\u{1b}[0m0 pool_sats=4900000000 claimants=4 pool_ehash=1500 allocated_sats=4899999998 entered_at_height=160\n\
                   2026-09-29T01:31:20.2Z  INFO ehash_mint::keyset::manager: Carrying unallocated payout sats to the next payout unallocated_sats=2\n";
        let records = parse_payout_ledger(log, 0).unwrap();
        assert_eq!(
            records,
            vec![PayoutRecord {
                payout_sats: 5_000_000_000,
                carry_in: Some(0),
                pool_sats: 4_900_000_000,
                claimants: 4,
                pool_ehash: 1500,
                allocated_sats: 4_899_999_998,
                carried_out: 2,
                skipped: 0,
            }]
        );
        assert_payout_ledger(&records).unwrap();
    }

    #[test]
    fn ledger_rejects_lost_or_invented_carry_over() {
        let lost = [
            distributing(1000, 0, 980, 1, 0, 0),
            carrying(980),
            distributing(1000, 0, 980, 1, 500, 980),
        ]
        .concat();
        assert!(assert_payout_ledger(&parse_payout_ledger(&lost, 0).unwrap()).is_err());

        let kept = [distributing(1000, 0, 980, 1, 500, 900), carrying(80)].concat();
        assert!(assert_payout_ledger(&parse_payout_ledger(&kept, 0).unwrap()).is_err());

        let unbalanced = distributing(1000, 0, 980, 1, 500, 970);
        assert!(assert_payout_ledger(&parse_payout_ledger(&unbalanced, 0).unwrap()).is_err());
    }
}
