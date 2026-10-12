use super::{Database, storage_error};
use crate::core::{AppError, SearchSpec};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

const MAX_HISTORY: usize = 100;
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHistory {
    pub id: i64,
    pub spec: SearchSpec,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Rating, Site};
    use crate::storage::{MIGRATIONS, migrate};
    fn database() -> Database {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        Database { connection }
    }
    fn spec(tag: &str) -> SearchSpec {
        let mut spec = SearchSpec::new(Site::Yandere, Rating::All, 2, 24);
        spec.tags = vec![tag.into()];
        spec
    }
    #[test]
    fn history_caps_promotes_and_pages_without_duplicates() {
        let mut db = database();
        for index in 0..110 {
            db.save_search(spec(&format!("tag_{index}"))).unwrap();
        }
        assert_eq!(read(&db.connection).unwrap().len(), 100);
        db.save_search(spec("tag_10")).unwrap();
        let history = read(&db.connection).unwrap();
        assert_eq!(history.len(), 100);
        assert_eq!(history[0].spec.tags, vec!["tag_10"]);
        assert_eq!(history[0].spec.page, 1);
        let mut before = None;
        let mut ids = Vec::new();
        loop {
            let page = db
                .search_history(HistoryQuery { before, limit: 20 })
                .unwrap();
            ids.extend(page.items.iter().map(|item| item.id));
            before = page.next_before;
            if before.is_none() {
                break;
            }
        }
        assert_eq!(ids.len(), 100);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 100);
        assert!(
            db.search_history(HistoryQuery {
                before: Some(0),
                limit: 20
            })
            .is_err()
        );
        assert!(
            db.search_history(HistoryQuery {
                before: None,
                limit: 49
            })
            .is_err()
        );
    }
    #[test]
    fn failed_insert_rolls_back_latest_query_and_promotion() {
        let mut db = database();
        db.save_search(spec("tattoo")).unwrap();
        let before = serde_json::to_string(&read(&db.connection).unwrap()).unwrap();
        db.connection.execute_batch("CREATE TRIGGER fail_history BEFORE INSERT ON search_history BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
        assert!(db.save_search(spec("landscape")).is_err());
        assert!(db.save_search(spec("tattoo")).is_err());
        assert_eq!(
            serde_json::to_string(&read(&db.connection).unwrap()).unwrap(),
            before
        );
        assert_eq!(
            db.settings().unwrap().last_search.unwrap().tags,
            vec!["tattoo"]
        );
    }
    #[test]
    fn clear_preserves_settings_and_corrupt_records_are_not_discarded() {
        let mut db = database();
        db.save_search(spec("tattoo")).unwrap();
        db.save_rating(Rating::Safe).unwrap();
        let settings = serde_json::to_string(&db.settings().unwrap()).unwrap();
        db.clear_search_history().unwrap();
        assert!(read(&db.connection).unwrap().is_empty());
        assert_eq!(
            serde_json::to_string(&db.settings().unwrap()).unwrap(),
            settings
        );
        db.connection
            .execute("INSERT INTO search_history(spec) VALUES ('{}')", [])
            .unwrap();
        assert!(db.clear_search_history().is_err());
        assert!(db.save_search(spec("tattoo")).is_err());
        assert_eq!(
            db.connection
                .query_row("SELECT spec FROM search_history", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "{}"
        );
    }
    #[test]
    fn migration_preserves_latest_query_and_is_idempotent() {
        let mut connection = Connection::open_in_memory().unwrap();
        migrate(&mut connection, &MIGRATIONS[..7]).unwrap();
        let mut saved = spec("tattoo");
        saved.page = 1;
        connection
            .execute(
                "UPDATE settings SET last_search=?1, rating='safe'",
                [serde_json::to_string(&saved).unwrap()],
            )
            .unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let db = Database { connection };
        assert_eq!(read(&db.connection).unwrap().len(), 1);
        assert_eq!(read(&db.connection).unwrap()[0].spec.tags, vec!["tattoo"]);
        assert_eq!(db.settings().unwrap().rating, Rating::Safe);
    }
    #[test]
    fn structured_rating_site_and_limit_remain_distinct() {
        let mut db = database();
        db.save_search(spec("tattoo")).unwrap();
        let mut safe = spec("tattoo");
        safe.rating = Rating::Safe;
        db.save_search(safe).unwrap();
        let mut limited = spec("tattoo");
        limited.limit = 12;
        db.save_search(limited).unwrap();
        db.save_search(SearchSpec::new(Site::Konachan, Rating::All, 1, 24))
            .unwrap();
        assert_eq!(read(&db.connection).unwrap().len(), 4);
        db.clear_search_history().unwrap();
        assert_eq!(
            db.settings().unwrap().last_search.unwrap().site,
            Site::Konachan
        );
    }
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HistoryQuery {
    pub before: Option<i64>,
    pub limit: u32,
}
impl HistoryQuery {
    pub fn validate(&self) -> Result<(), AppError> {
        if !(1..=48).contains(&self.limit) || self.before.is_some_and(|id| id <= 0) {
            return Err(AppError::new("invalid_input", "查询历史分页参数无效"));
        }
        Ok(())
    }
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub items: Vec<SearchHistory>,
    pub next_before: Option<i64>,
}

pub(super) fn read(connection: &Connection) -> Result<Vec<SearchHistory>, AppError> {
    let mut statement = connection
        .prepare("SELECT history_id,spec FROM search_history ORDER BY history_id DESC LIMIT 101")
        .map_err(storage_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(storage_error)?;
    let mut history = Vec::new();
    for row in rows {
        let (id, json) = row.map_err(storage_error)?;
        let invalid = || AppError::new("storage_contract", "查询历史结构无效，原记录已保留");
        let spec: SearchSpec = serde_json::from_str(&json).map_err(|_| invalid())?;
        let spec = spec.normalized().map_err(|_| invalid())?;
        spec.validate_list_capability().map_err(|_| invalid())?;
        if id <= 0 || spec.page != 1 {
            return Err(invalid());
        }
        history.push(SearchHistory { id, spec });
    }
    if history.len() > MAX_HISTORY {
        return Err(AppError::new(
            "storage_contract",
            "查询历史超出上限，原记录已保留",
        ));
    }
    Ok(history)
}

impl Database {
    pub fn search_history(&self, query: HistoryQuery) -> Result<HistoryPage, AppError> {
        query.validate()?;
        let mut items: Vec<_> = read(&self.connection)?
            .into_iter()
            .filter(|item| query.before.is_none_or(|before| item.id < before))
            .take(query.limit as usize + 1)
            .collect();
        let has_next = items.len() > query.limit as usize;
        items.truncate(query.limit as usize);
        let next_before = if has_next {
            items.last().map(|item| item.id)
        } else {
            None
        };
        Ok(HistoryPage { items, next_before })
    }
    pub fn clear_search_history(&mut self) -> Result<(), AppError> {
        let tx = self.connection.transaction().map_err(storage_error)?;
        read(&tx)?;
        tx.execute("DELETE FROM search_history", [])
            .map_err(storage_error)?;
        tx.commit().map_err(storage_error)
    }
}
