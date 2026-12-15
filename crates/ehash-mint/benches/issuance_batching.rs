use cdk::nuts::SecretKey;
use criterion::{black_box, criterion_group, criterion_main, BatchSize, Criterion};
use ehash_mint::config::{default_tranches, MintConfig};
use ehash_mint::keyset::{
    KeysetLifecycle, KeysetLifecycleConfig, KeysetLifecycleManager, KeysetStore, RotateCallback,
};
use ehash_mint::mint::{EhashCdkMint, EpochFlush};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;
use tokio::runtime::Runtime;

const SHARES_PER_BATCH: usize = 64;
const TRANCHES: usize = 5;

fn credits() -> Vec<(usize, u64)> {
    (0..SHARES_PER_BATCH).map(|i| (i % TRANCHES, 1)).collect()
}

const QUOTE_COUNT: usize = 1_000;

fn secret_key_for(i: usize) -> SecretKey {
    let mut bytes = [0u8; 32];
    bytes[0] = 1;
    bytes[1..9].copy_from_slice(&(i as u64).to_le_bytes());
    SecretKey::from_slice(&bytes).expect("valid deterministic secret key")
}

fn mint_with_quotes(rt: &Runtime) -> (TempDir, EhashCdkMint, cdk::nuts::PublicKey) {
    let dir = tempfile::tempdir().expect("tempdir");
    let config = MintConfig {
        listen_host: "127.0.0.1".to_string(),
        listen_port: 8092,
        name: "Benchmark mint".to_string(),
        description: "Quote lookup benchmark".to_string(),
        base_reward: 100,
        block_bonus_multiplier: 100,
        quote_expiry_secs: 86400,
        mint_seed: None,
    };
    let mint = rt
        .block_on(EhashCdkMint::new(
            config,
            1,
            dir.path().join("quote-lookup.db"),
            [7u8; 32],
        ))
        .expect("mint");

    let target = secret_key_for(0).public_key();
    let flushes: Vec<EpochFlush> = (0..QUOTE_COUNT)
        .map(|i| {
            let pubkey = secret_key_for(i).public_key().to_bytes().to_vec();
            EpochFlush {
                pubkey_hex: hex::encode(&pubkey),
                pubkey,
                total_amount: 1,
                share_hashes: vec![format!("{i:064x}")],
                block_found: false,
                tranche_amounts: vec![(0, 1)],
                tranche_index: 0,
            }
        })
        .collect();
    rt.block_on(mint.batch_create_quotes(flushes))
        .expect("seed quotes");

    (dir, mint, target)
}

fn file_store_with_keysets(rt: &Runtime) -> (TempDir, KeysetStore) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = KeysetStore::new(dir.path().join("issuance-bench.db")).expect("store");
    rt.block_on(async {
        for tranche in 0..TRANCHES {
            store
                .upsert(KeysetLifecycle::new_active(format!("ks{tranche}"), tranche))
                .await
                .expect("seed keyset");
        }
    });
    (dir, store)
}

fn manager_with_keysets(rt: &Runtime) -> (TempDir, KeysetLifecycleManager) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store =
        Arc::new(KeysetStore::new(dir.path().join("manager-issuance-bench.db")).expect("store"));
    let manager =
        KeysetLifecycleManager::new(KeysetLifecycleConfig::default(), store, default_tranches());

    let counter = Arc::new(AtomicU64::new(100));
    let rotate_cb: RotateCallback = Box::new(move |_tranche| {
        let counter = Arc::clone(&counter);
        Box::pin(async move {
            let n = counter.fetch_add(1, Ordering::SeqCst);
            Ok(format!("keyset_rotated_{n}"))
        })
    });

    rt.block_on(manager.set_rotate_callback(rotate_cb));
    rt.block_on(manager.initialize_active_keysets("keyset0".to_string()))
        .expect("initialize keysets");
    (dir, manager)
}

fn bench_store_batching(c: &mut Criterion) {
    let rt = Runtime::new().expect("tokio runtime");
    let mut group = c.benchmark_group("keyset_store_issuance");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(10));

    group.bench_function("per_share", |b| {
        b.iter_batched(
            || {
                let (_dir, store) = file_store_with_keysets(&rt);
                let increments: Vec<(String, u64)> = (0..SHARES_PER_BATCH)
                    .map(|i| (format!("ks{}", i % TRANCHES), 1))
                    .collect();
                (_dir, store, increments)
            },
            |(_dir, store, increments)| {
                rt.block_on(async {
                    for (keyset_id, amount) in &increments {
                        black_box(store.record_issued(keyset_id, *amount).await.unwrap());
                    }
                });
            },
            BatchSize::PerIteration,
        );
    });

    group.bench_function("one_transaction", |b| {
        b.iter_batched(
            || {
                let (_dir, store) = file_store_with_keysets(&rt);
                let increments: Vec<(String, u64)> = (0..SHARES_PER_BATCH)
                    .map(|i| (format!("ks{}", i % TRANCHES), 1))
                    .collect();
                (_dir, store, increments)
            },
            |(_dir, store, increments)| {
                rt.block_on(async {
                    black_box(store.record_issued_batch(&increments).await.unwrap());
                });
            },
            BatchSize::PerIteration,
        );
    });

    group.finish();
}

fn bench_manager_batching(c: &mut Criterion) {
    let rt = Runtime::new().expect("tokio runtime");
    let mut group = c.benchmark_group("keyset_manager_issuance");
    group.sample_size(50);

    group.bench_function("per_share", |b| {
        b.iter_batched(
            || (manager_with_keysets(&rt), credits()),
            |((_dir, manager), credits)| {
                rt.block_on(async {
                    for (tranche, amount) in &credits {
                        black_box(
                            manager
                                .record_issued_for_tranche(*tranche, *amount)
                                .await
                                .unwrap(),
                        );
                    }
                });
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function("one_lock_and_transaction", |b| {
        b.iter_batched(
            || (manager_with_keysets(&rt), credits()),
            |((_dir, manager), credits)| {
                rt.block_on(async {
                    black_box(
                        manager
                            .record_issued_batch_for_tranches(&credits)
                            .await
                            .unwrap(),
                    );
                });
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

fn bench_quote_lookup(c: &mut Criterion) {
    let rt = Runtime::new().expect("tokio runtime");
    let mut group = c.benchmark_group("nut28_quote_lookup");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(10));

    group.bench_function("full_table_scan", |b| {
        b.iter_batched(
            || mint_with_quotes(&rt),
            |(_dir, mint, target)| {
                rt.block_on(async {
                    let quotes = mint.mint().localstore().get_mint_quotes().await.unwrap();
                    black_box(
                        quotes
                            .iter()
                            .filter(|quote| quote.pubkey.as_ref() == Some(&target))
                            .count(),
                    );
                });
            },
            BatchSize::PerIteration,
        );
    });

    group.bench_function("pubkey_index", |b| {
        b.iter_batched(
            || mint_with_quotes(&rt),
            |(_dir, mint, target)| {
                rt.block_on(async {
                    black_box(mint.get_quotes_by_pubkey(&target).await.unwrap().len());
                });
            },
            BatchSize::PerIteration,
        );
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_store_batching,
    bench_manager_batching,
    bench_quote_lookup
);
criterion_main!(benches);
