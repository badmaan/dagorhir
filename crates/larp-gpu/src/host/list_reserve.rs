//! Exchange a closed, finished list for an empty recording. The worker
//! exclusively owns each retired list until Reset completes. The recording
//! lease goes with the native list and follows its usual close/fence path.

use super::{ID3D12GraphicsCommandList as List, ID3D12GraphicsCommandList7 as List7, Interface};
use crate::allocators::{self, COPY, DIRECT, Lease};
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

struct Stock<T> {
    // Each slot begins without a list. Only the initial fill creates one.
    closed: Vec<Option<T>>,
    open: VecDeque<(T, Lease)>,
}

impl<T> Stock<T> {
    fn new(depth: usize) -> Mutex<Self> {
        Mutex::new(Self {
            closed: (0..depth).map(|_| None).collect(),
            open: VecDeque::with_capacity(depth),
        })
    }

    fn fill(
        stock: &Mutex<Self>,
        create: impl FnOnce() -> Option<T>,
        reset: impl FnOnce(&T) -> Option<Lease>,
    ) -> bool {
        let Some(spare) = stock.lock().unwrap_or_else(|e| e.into_inner()).closed.pop() else {
            return false;
        };
        // No driver calls under the lock. A failed slot is retired for good.
        if let Some(list) = spare.or_else(create)
            && let Some(lease) = reset(&list)
        {
            stock.lock().unwrap_or_else(|e| e.into_inner()).open.push_back((list, lease));
        }
        true
    }

    fn take(stock: &Mutex<Self>, worker: &std::thread::Thread, swap: impl FnOnce(&mut T)) -> Option<Lease> {
        let mut stock = stock.try_lock().ok()?;
        let (mut list, lease) = stock.open.pop_front()?;
        swap(&mut list);
        stock.closed.push(Some(list));
        drop(stock);
        worker.unpark();
        Some(lease)
    }
}

struct Reserve {
    title: Mutex<Stock<(List, List7)>>,
    small: Mutex<Stock<List>>,
    copy: Mutex<Stock<List>>,
    worker: std::thread::Thread,
}

fn reserve() -> Option<&'static Reserve> {
    static RESERVE: OnceLock<Option<Reserve>> = OnceLock::new();
    RESERVE.get_or_init(|| {
        if !std::env::var_os("LARP_LIST_PREOPEN").is_some_and(|v| v == "1") {
            return None;
        }
        let handle = std::thread::Builder::new().name("larp-list-reset".into()).spawn(|| {
            if let Some(reserve) = RESERVE.wait()
                && let Some(host) = super::host()
            {
                reserve.run(host);
            }
        }).ok()?;
        Some(Reserve {
            title: Stock::new(8),
            small: Stock::new(2),
            copy: Stock::new(4),
            worker: handle.thread().clone(),
        })
    }).as_ref()
}

impl Reserve {
    fn run(&self, host: &super::Host) {
        larp_tracy::thread_name("larp-list-reset");
        loop {
            // One turn each so a burst of title resets cannot starve uploads.
            let title = Stock::fill(&self.title, || {
                let list = host.closed_list(DIRECT)?;
                #[cfg(feature = "diagnostics")]
                crate::passes::watch(&list);
                let list7 = list.cast().ok()?;
                Some((list, list7))
            }, |(list, _)| allocators::open(DIRECT, list).ok());
            let small = Stock::fill(&self.small, || host.closed_list(DIRECT), |list| allocators::open(DIRECT, list).ok());
            let copy = Stock::fill(&self.copy, || host.closed_list(COPY), |list| allocators::open(COPY, list).ok());
            if !title && !small && !copy {
                std::thread::park();
            }
        }
    }
}

pub(super) fn title(list: &mut List, list7: &mut List7) -> Option<Lease> {
    let reserve = reserve()?;
    Stock::take(&reserve.title, &reserve.worker, |next| {
        std::mem::swap(list, &mut next.0);
        std::mem::swap(list7, &mut next.1);
    })
}

pub(super) fn small(list: &mut List) -> Option<Lease> {
    let reserve = reserve()?;
    Stock::take(&reserve.small, &reserve.worker, |next| std::mem::swap(list, next))
}

pub(super) fn copy(list: &mut List) -> Option<Lease> {
    let reserve = reserve()?;
    Stock::take(&reserve.copy, &reserve.worker, |next| std::mem::swap(list, next))
}
