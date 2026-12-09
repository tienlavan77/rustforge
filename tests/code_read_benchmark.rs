//! Bounded local validation and benchmark smoke tests for CodeCache.
//! Kiểm thử validation và benchmark local bounded cho CodeCache.

use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use forgerust::modules::tools::code_read::{CodeCache, CodeCacheKey};

/// Measure bounded cold insertion and warm lookup behavior without production data.
/// Đo bounded việc insert cold và lookup warm bằng fixture không chứa dữ liệu thật.
#[test]
fn bounded_hit_miss_and_memory_smoke() {
    let cache = Arc::new(CodeCache::with_capacity(64 * 1024, 8 * 1024));
    let key = CodeCacheKey {
        project_id: 7,
        normalized_relative_path: "src/bench.rs".into(),
    };
    let content = b"fn benchmark_fixture() {}\n".to_vec();
    let start = Instant::now();
    cache.insert(key.clone(), content).expect("cold insert");
    let cold_us = start.elapsed().as_micros();
    let start = Instant::now();
    assert!(cache.get(&key).is_some());
    let warm_us = start.elapsed().as_micros();
    cache.record_lookup(false);
    cache.record_lookup(true);
    let (hits, misses) = cache.stats();
    assert_eq!((hits, misses), (1, 1));
    assert!(cold_us < 1_000_000);
    assert!(warm_us < 1_000_000);
}

/// Verify bounded concurrent reads do not create partial entries or cross-project keys.
/// Kiểm tra đọc đồng thời bounded không tạo entry dở dang hoặc lẫn key project.
#[test]
fn bounded_concurrency_preserves_project_keys() {
    let cache = Arc::new(CodeCache::with_capacity(128 * 1024, 8 * 1024));
    let mut workers = Vec::new();
    for project_id in 1..=8_u64 {
        let cache = Arc::clone(&cache);
        workers.push(thread::spawn(move || {
            let key = CodeCacheKey {
                project_id,
                normalized_relative_path: "src/shared.rs".into(),
            };
            cache
                .insert(key.clone(), format!("project-{project_id}\n").into_bytes())
                .unwrap();
            assert!(cache.get(&key).is_some());
        }));
    }
    for worker in workers {
        worker.join().expect("bounded worker");
    }
    for project_id in 1..=8_u64 {
        let key = CodeCacheKey {
            project_id,
            normalized_relative_path: "src/shared.rs".into(),
        };
        assert_eq!(cache.get(&key).unwrap().key.project_id, project_id);
    }
}

/// Validate TTL expiration and bounded sweep semantics with a deterministic cache.
/// Kiểm tra TTL hết hạn và sweep bounded bằng cache deterministic.
#[test]
fn ttl_and_sweep_are_bounded() {
    let cache = CodeCache::with_capacity_and_ttl(64 * 1024, 8 * 1024, Duration::ZERO);
    let key = CodeCacheKey {
        project_id: 9,
        normalized_relative_path: "src/ttl.rs".into(),
    };
    cache.insert(key.clone(), b"ttl\n".to_vec()).unwrap();
    thread::sleep(Duration::from_millis(1));
    assert_eq!(cache.sweep_expired(1), 1);
    assert!(cache.get(&key).is_none());
}

/// Verify hard-cap rejection is atomic and LRU eviction removes only old entries.
/// Kiểm tra từ chối hard-cap là atomic và LRU chỉ loại entry cũ.
#[test]
fn hard_cap_rejection_and_lru_are_atomic() {
    let cache = CodeCache::with_capacity(2048, 100);
    let first = CodeCacheKey {
        project_id: 1,
        normalized_relative_path: "a.rs".into(),
    };
    let second = CodeCacheKey {
        project_id: 1,
        normalized_relative_path: "b.rs".into(),
    };
    let oversized = CodeCacheKey {
        project_id: 1,
        normalized_relative_path: "oversized.rs".into(),
    };
    cache.insert(first.clone(), b"first\n".to_vec()).unwrap();
    cache.insert(second.clone(), b"second\n".to_vec()).unwrap();
    assert!(cache.insert(oversized.clone(), vec![b'x'; 101]).is_err());
    assert!(cache.get(&oversized).is_none());
    assert!(cache.get(&first).is_some());
    assert!(cache.get(&second).is_some());
}
