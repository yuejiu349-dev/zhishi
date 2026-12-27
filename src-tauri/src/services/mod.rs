pub mod ai;
pub mod attachment;
pub mod backup;
pub mod contracts;
pub mod error;
pub mod fsutil;
pub mod lesson;
pub mod library;
pub mod policy;
pub mod repository;
pub mod schedule;
pub mod workstation;
pub mod workspace;

use crate::crypto::random_bytes;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct DataPaths {
    pub root: PathBuf,
    pub database: PathBuf,
    pub attachments: PathBuf,
    pub backups: PathBuf,
    pub staging: PathBuf,
}

impl DataPaths {
    pub fn new(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref().to_path_buf();
        let data = root.join("data");
        Self {
            database: data.join("zhishi.db"),
            attachments: data.join("attachments"),
            backups: root.join("backups"),
            staging: root.join("staging"),
            root,
        }
    }

    pub fn attachment_path(&self, sha256: &str) -> PathBuf {
        self.attachments
            .join(&sha256[..2])
            .join(format!("{sha256}.zsa"))
    }
}

pub(crate) fn random_id(prefix: &str) -> String {
    format!("{}-{}", prefix, hex::encode(random_bytes(16)))
}

fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = (days - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

pub(crate) fn iso8601_at(seconds: u64) -> String {
    let (year, month, day) = civil_from_days((seconds / 86_400) as i64);
    let remainder = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        remainder / 3_600,
        (remainder % 3_600) / 60,
        remainder % 60
    )
}

pub(crate) pub(crate) fn iso8601_now() -> String {
    iso8601_at(unix_seconds())
}

pub(crate) fn iso8601_after(seconds: u64) -> String {
    iso8601_at(unix_seconds().saturating_add(seconds))
}

/// 当前时刻 + 指定分钟的 ISO8601（UTC），用于数据授权等短时效时间戳。
pub(crate) fn iso8601_after_minutes(minutes: i64) -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
        + minutes * 60;
    format_iso8601_utc(seconds.div_euclid(86_400), seconds.rem_euclid(86_400))
}
