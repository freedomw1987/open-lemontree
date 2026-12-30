//! 有界指數退避；attempt 由 1 開始，耗盡後只進 dead_letter，絕不無限重試。

use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    base_delay: Duration,
    max_delay: Duration,
    max_attempts: u32,
}

impl RetryPolicy {
    pub fn new(
        base_delay: Duration,
        max_delay: Duration,
        max_attempts: u32,
    ) -> Result<Self, &'static str> {
        if !(3..=20).contains(&max_attempts) || max_delay < base_delay {
            return Err("retry policy requires 3..=20 attempts and max_delay >= base_delay");
        }
        Ok(Self {
            base_delay,
            max_delay,
            max_attempts,
        })
    }

    pub fn delay_after_failure(&self, completed_attempt: u32) -> Duration {
        let shift = completed_attempt.saturating_sub(1).min(20);
        let factor = 2_u32.saturating_pow(shift);
        self.base_delay.saturating_mul(factor).min(self.max_delay)
    }

    pub fn is_dead_letter(&self, completed_attempts: u32) -> bool {
        completed_attempts >= self.max_attempts
    }

    pub fn max_attempts(&self) -> u32 {
        self.max_attempts
    }
}
