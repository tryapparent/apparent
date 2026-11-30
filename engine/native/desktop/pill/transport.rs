impl Session {
    pub(super) fn draw_tip(&self, generation: u64) -> Option<u32> {
        self.draw_tip
            .filter(|(checked, _)| *checked == generation)
            .and_then(|(_, duration)| duration)
    }

    pub(super) fn draw_tip_checked(&self, generation: u64) -> bool {
        self.draw_tip.is_some_and(|(checked, _)| checked == generation)
    }

    pub(super) fn check_draw_tip(&mut self, generation: u64, duration: Option<u32>) {
        self.draw_tip = Some((generation, duration));
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        let (lock, wake) = &*self.mailbox;
        lock.lock().unwrap().closed = true;
        wake.notify_one();
        if let Some(mut child) = self.child.take() {
            std::thread::spawn(move || {
                for _ in 0..20 {
                    if !matches!(child.try_wait(), Ok(None)) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                let _ = child.kill();
                let _ = child.wait();
            });
        }
    }
}
