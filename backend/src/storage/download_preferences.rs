//! 保留 schema 19 `download_preferences` 表的启动预检校验；生产界面按每图明确选择变体，不再读写全局偏好。
use super::{AppError, Database, storage_error};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DownloadPreference {
    Preview,
    Sample,
    Jpeg,
    Original,
}

impl Database {
    pub fn download_preference(&self) -> Result<DownloadPreference, AppError> {
        let value: String = self
            .connection
            .query_row(
                "SELECT variant FROM download_preferences WHERE singleton=1",
                [],
                |row| row.get(0),
            )
            .map_err(storage_error)?;
        match value.as_str() {
            "preview" => Ok(DownloadPreference::Preview),
            "sample" => Ok(DownloadPreference::Sample),
            "jpeg" => Ok(DownloadPreference::Jpeg),
            "original" => Ok(DownloadPreference::Original),
            _ => Err(AppError::new(
                "storage_contract",
                "默认保存设置无效，原数据已保留",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{MIGRATIONS, migrate};

    #[test]
    fn old_databases_gain_preview_default_without_changing_existing_data() {
        for version in 1..MIGRATIONS.len() {
            let mut connection = rusqlite::Connection::open_in_memory().unwrap();
            migrate(&mut connection, &MIGRATIONS[..version]).unwrap();
            connection.execute_batch("UPDATE settings SET rating='safe'; INSERT INTO posts VALUES('yandere',123,32,24,'kept','safe',9); INSERT INTO local_favorites(site,post_id) VALUES('yandere',123);").unwrap();
            migrate(&mut connection, MIGRATIONS).unwrap();
            let db = Database { connection };
            assert_eq!(
                db.download_preference().unwrap(),
                DownloadPreference::Preview
            );
            assert_eq!(db.settings().unwrap().rating, crate::core::Rating::Safe);
            assert_eq!(
                db.connection
                    .query_row(
                        "SELECT count(*) FROM local_favorites WHERE post_id=123",
                        [],
                        |row| row.get::<_, u32>(0)
                    )
                    .unwrap(),
                1
            );
        }
    }

    #[test]
    fn invalid_preference_and_missing_singleton_are_errors_not_silent_defaults() {
        for raw in ["null", "1", r#""unknown""#, r#"{"variant":"jpeg"}"#] {
            assert!(serde_json::from_str::<DownloadPreference>(raw).is_err());
        }
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let db = Database { connection };
        db.connection.execute_batch("PRAGMA ignore_check_constraints=ON; UPDATE download_preferences SET variant='unknown';").unwrap();
        assert_eq!(
            db.download_preference().unwrap_err().code,
            "storage_contract"
        );
        db.connection
            .execute_batch("DELETE FROM download_preferences")
            .unwrap();
        assert!(db.download_preference().is_err());
    }
}
