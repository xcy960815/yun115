use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{Mutex as AsyncMutex, Notify};

/// 下载并发与全局限速的共享句柄；设置保存后无需重建管理器。
#[derive(Clone)]
pub struct DownloadLimits {
    inner: Arc<DownloadLimitsInner>,
}

struct DownloadLimitsInner {
    state: std::sync::RwLock<LimitsState>,
    changed: Notify,
    active: Mutex<usize>,
    next_slot: AsyncMutex<tokio::time::Instant>,
}

#[derive(Clone, Copy)]
struct LimitsState {
    concurrency: usize,
    rate_limit_bps: u64,
}

impl DownloadLimits {
    pub fn new(concurrency: u8, rate_limit_kib: u32) -> Self {
        Self {
            inner: Arc::new(DownloadLimitsInner {
                state: std::sync::RwLock::new(LimitsState {
                    concurrency: usize::from(concurrency),
                    rate_limit_bps: u64::from(rate_limit_kib) * 1024,
                }),
                changed: Notify::new(),
                active: Mutex::new(0),
                next_slot: AsyncMutex::new(tokio::time::Instant::now()),
            }),
        }
    }

    pub fn update(&self, concurrency: u8, rate_limit_kib: u32) {
        {
            let mut state = self
                .inner
                .state
                .write()
                .unwrap_or_else(|poison| poison.into_inner());
            state.concurrency = usize::from(concurrency);
            state.rate_limit_bps = u64::from(rate_limit_kib) * 1024;
        }
        self.inner.changed.notify_waiters();
    }

    fn concurrency(&self) -> usize {
        self.inner
            .state
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .concurrency
    }

    fn rate_limit_bps(&self) -> u64 {
        self.inner
            .state
            .read()
            .unwrap_or_else(|poison| poison.into_inner())
            .rate_limit_bps
    }
}

pub(super) struct SlotGate {
    limits: DownloadLimits,
}

pub(super) struct SlotGuard {
    gate: Arc<SlotGate>,
}

impl SlotGate {
    pub(super) fn new(limits: DownloadLimits) -> Arc<Self> {
        Arc::new(Self { limits })
    }

    pub(super) fn wake_one(&self) {
        self.limits.inner.changed.notify_one();
    }

    pub(super) async fn acquire(self: &Arc<Self>) -> SlotGuard {
        loop {
            let notified = self.limits.inner.changed.notified();
            {
                let mut active = self
                    .limits
                    .inner
                    .active
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                if *active < self.limits.concurrency() {
                    *active += 1;
                    return SlotGuard { gate: self.clone() };
                }
            }
            notified.await;
        }
    }
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        let mut active = self
            .gate
            .limits
            .inner
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *active = active.saturating_sub(1);
        drop(active);
        // 每个释放的槽位只唤醒一个等待者，避免大批量任务同时争抢。
        self.gate.limits.inner.changed.notify_one();
    }
}

pub(super) struct RateGate {
    limits: DownloadLimits,
}

impl RateGate {
    pub(super) fn new(limits: DownloadLimits) -> Self {
        Self { limits }
    }

    /// 预留全局限速时间片；0 表示不限速。
    pub(super) async fn wait(&self, bytes: usize) {
        let rate = self.limits.rate_limit_bps();
        if rate == 0 || bytes == 0 {
            return;
        }
        let delay = {
            let mut next_slot = self.limits.inner.next_slot.lock().await;
            let now = tokio::time::Instant::now();
            let start = (*next_slot).max(now);
            *next_slot = start + Duration::from_secs_f64(bytes as f64 / rate as f64);
            start.saturating_duration_since(now)
        };
        tokio::time::sleep(delay).await;
    }
}

#[cfg(test)]
mod tests {
    use tokio::time::timeout;

    use super::*;

    #[test]
    fn concurrency_limit_updates_for_waiting_tasks() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            let limits = DownloadLimits::new(1, 0);
            let gate = SlotGate::new(limits.clone());
            let first = gate.acquire().await;
            let (sender, mut receiver) = tokio::sync::oneshot::channel();
            let waiting_gate = gate.clone();
            let waiter = tokio::spawn(async move {
                let _slot = waiting_gate.acquire().await;
                let _ = sender.send(());
            });

            assert!(
                timeout(Duration::from_millis(100), &mut receiver)
                    .await
                    .is_err()
            );
            limits.update(2, 0);
            timeout(Duration::from_secs(1), &mut receiver)
                .await
                .unwrap()
                .unwrap();
            drop(first);
            waiter.await.unwrap();
        });
    }

    #[test]
    fn updates_shared_download_limits() {
        let limits = DownloadLimits::new(1, 0);
        limits.update(5, 128);
        assert_eq!(limits.concurrency(), 5);
        assert_eq!(limits.rate_limit_bps(), 128 * 1024);
    }

    #[tokio::test]
    async fn different_account_gates_share_global_concurrency_and_rate_budget() {
        let limits = DownloadLimits::new(1, 128);
        let first = SlotGate::new(limits.clone());
        let second = SlotGate::new(limits.clone());
        let slot = first.acquire().await;
        assert!(
            timeout(Duration::from_millis(20), second.acquire())
                .await
                .is_err()
        );
        drop(slot);
        let _second_slot = timeout(Duration::from_secs(1), second.acquire())
            .await
            .unwrap();
        let first_rate = RateGate::new(limits.clone());
        let second_rate = RateGate::new(limits);
        first_rate.wait(128 * 1024).await;
        assert!(
            timeout(Duration::from_millis(20), second_rate.wait(1))
                .await
                .is_err()
        );
    }
}
