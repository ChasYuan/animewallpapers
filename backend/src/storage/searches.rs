use super::{Database, storage_error};
use crate::core::{AppError, SearchSpec};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

pub const MAX_SAVED_SEARCHES: usize = 20;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedSearch {
    #[serde(serialize_with = "super::ipc_integer::serialize")]
    pub id: i64,
    pub name: String,
    pub spec: SearchSpec,
    pub is_home: bool,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MoveDirection {
    Up,
    Down,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum SavedSearchAction {
    Create {
        name: String,
        spec: SearchSpec,
    },
    Rename {
        #[serde(deserialize_with = "super::ipc_integer::deserialize")]
        id: i64,
        name: String,
    },
    Replace {
        #[serde(deserialize_with = "super::ipc_integer::deserialize")]
        id: i64,
        spec: SearchSpec,
    },
    Delete {
        #[serde(deserialize_with = "super::ipc_integer::deserialize")]
        id: i64,
    },
    DeleteMany {
        #[serde(deserialize_with = "super::ipc_integer::deserialize_vec")]
        ids: Vec<i64>,
    },
    Reorder {
        #[serde(deserialize_with = "super::ipc_integer::deserialize_vec")]
        ids: Vec<i64>,
    },
    Move {
        #[serde(deserialize_with = "super::ipc_integer::deserialize")]
        id: i64,
        direction: MoveDirection,
    },
    SetHome {
        #[serde(default, deserialize_with = "super::ipc_integer::deserialize_option")]
        id: Option<i64>,
    },
}

fn valid_name(name: &str) -> Result<&str, AppError> {
    if name.chars().any(char::is_control) {
        return Err(AppError::new("invalid_input", "搜索名称不允许控制字符"));
    }
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err(AppError::new(
            "invalid_input",
            "搜索名称需为1～60个字符且不含控制字符",
        ));
    }
    Ok(name)
}

impl SavedSearchAction {
    pub fn validate(&self) -> Result<(), AppError> {
        match self {
            Self::Create { name, spec } => {
                valid_name(name)?;
                crate::sites::validate_query(&spec.normalized()?)?;
            }
            Self::Rename { id, name } => {
                valid_id(*id)?;
                valid_name(name)?;
            }
            Self::Replace { id, spec } => {
                valid_id(*id)?;
                crate::sites::validate_query(&spec.normalized()?)?;
            }
            Self::Delete { id } | Self::Move { id, .. } => valid_id(*id)?,
            Self::DeleteMany { ids } | Self::Reorder { ids } => {
                if ids.is_empty()
                    || ids.len() > MAX_SAVED_SEARCHES
                    || ids.iter().collect::<std::collections::HashSet<_>>().len() != ids.len()
                {
                    return Err(AppError::new(
                        "invalid_input",
                        "批量操作须选择1～20条不同的标签收藏",
                    ));
                }
                for id in ids {
                    valid_id(*id)?;
                }
            }
            Self::SetHome { id } => {
                if let Some(id) = id {
                    valid_id(*id)?;
                }
            }
        }
        Ok(())
    }
}

fn valid_id(id: i64) -> Result<(), AppError> {
    if id <= 0 {
        return Err(AppError::new("invalid_input", "保存搜索标识无效"));
    }
    Ok(())
}

fn encoded_spec(spec: &SearchSpec) -> Result<String, AppError> {
    let mut spec = spec.normalized()?;
    crate::sites::validate_query(&spec)?;
    spec.page = 1;
    serde_json::to_string(&spec).map_err(|_| AppError::new("invalid_input", "无法保存查询条件"))
}

fn read(connection: &Connection) -> Result<Vec<SavedSearch>, AppError> {
    let mut statement = connection.prepare(
        "SELECT search_id, name, spec, position, search_id IS (SELECT home_search_id FROM settings WHERE singleton=1) FROM saved_searches ORDER BY position, search_id LIMIT 21",
    ).map_err(storage_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, bool>(4)?,
            ))
        })
        .map_err(storage_error)?;
    let mut searches = Vec::new();
    let invalid = || AppError::new("storage_contract", "保存搜索结构无效，原数据已保留");
    for row in rows {
        let (id, name, json, position, is_home) = row.map_err(storage_error)?;
        if position != searches.len() as i64 {
            return Err(invalid());
        }
        valid_id(id).map_err(|_| invalid())?;
        if valid_name(&name).map_err(|_| invalid())? != name {
            return Err(invalid());
        }
        let spec: SearchSpec = serde_json::from_str(&json).map_err(|_| invalid())?;
        let spec = spec.normalized().map_err(|_| invalid())?;
        crate::sites::validate_query(&spec).map_err(|_| invalid())?;
        if spec.page != 1 {
            return Err(invalid());
        }
        searches.push(SavedSearch {
            id,
            name,
            spec,
            is_home,
        });
    }
    if searches.len() > MAX_SAVED_SEARCHES {
        return Err(invalid());
    }
    Ok(searches)
}

impl Database {
    pub fn saved_searches(&self) -> Result<Vec<SavedSearch>, AppError> {
        read(&self.connection)
    }

    pub fn change_saved_search(
        &mut self,
        action: SavedSearchAction,
    ) -> Result<Vec<SavedSearch>, AppError> {
        action.validate()?;
        let tx = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(storage_error)?;
        // 先校验全部旧记录；损坏时不以编辑／删除操作静默重置。
        let mut searches = read(&tx)?;
        let lookup = |id| {
            searches
                .iter()
                .position(|item| item.id == id)
                .ok_or_else(|| {
                    AppError::new("saved_search_missing", "保存搜索已不存在，请刷新列表")
                })
        };
        let unique_name = |name: &str, except: Option<i64>| {
            if searches
                .iter()
                .any(|item| item.name == name && Some(item.id) != except)
            {
                Err(AppError::new(
                    "saved_search_exists",
                    "已有同名保存搜索，请使用其他名称",
                ))
            } else {
                Ok(())
            }
        };
        match action {
            SavedSearchAction::SetHome { id } => {
                if let Some(id) = id {
                    lookup(id)?;
                }
                let changed = tx
                    .execute(
                        "UPDATE settings SET home_search_id=?1 WHERE singleton=1",
                        params![id],
                    )
                    .map_err(storage_error)?;
                if changed != 1 {
                    return Err(AppError::new(
                        "storage_contract",
                        "本地设置记录缺失，原数据已保留",
                    ));
                }
            }
            SavedSearchAction::Create { name, spec } => {
                if searches.len() >= MAX_SAVED_SEARCHES {
                    return Err(AppError::new(
                        "saved_search_limit",
                        "最多保存20条搜索，请先移除不需要的条目",
                    ));
                }
                let name = valid_name(&name)?;
                unique_name(name, None)?;
                tx.execute(
                    "INSERT INTO saved_searches(name, spec, position) VALUES (?1, ?2, ?3)",
                    params![name, encoded_spec(&spec)?, searches.len() as i64],
                )
                .map_err(storage_error)?;
            }
            SavedSearchAction::Rename { id, name } => {
                lookup(id)?;
                let name = valid_name(&name)?;
                unique_name(name, Some(id))?;
                tx.execute(
                    "UPDATE saved_searches SET name=?1 WHERE search_id=?2",
                    params![name, id],
                )
                .map_err(storage_error)?;
            }
            SavedSearchAction::Replace { id, spec } => {
                lookup(id)?;
                tx.execute(
                    "UPDATE saved_searches SET spec=?1 WHERE search_id=?2",
                    params![encoded_spec(&spec)?, id],
                )
                .map_err(storage_error)?;
            }
            SavedSearchAction::Delete { id } => {
                let index = lookup(id)?;
                tx.execute("DELETE FROM saved_searches WHERE search_id=?1", params![id])
                    .map_err(storage_error)?;
                searches.remove(index);
                for (position, item) in searches.iter().enumerate() {
                    tx.execute(
                        "UPDATE saved_searches SET position=?1 WHERE search_id=?2",
                        params![position as i64, item.id],
                    )
                    .map_err(storage_error)?;
                }
            }
            SavedSearchAction::DeleteMany { ids } => {
                // 先核对整批身份；失效或落盘失败时整批回滚，不留下半批删除。
                for id in &ids {
                    lookup(*id)?;
                }
                for id in &ids {
                    tx.execute("DELETE FROM saved_searches WHERE search_id=?1", params![id])
                        .map_err(storage_error)?;
                }
                searches.retain(|item| !ids.contains(&item.id));
                for (position, item) in searches.iter().enumerate() {
                    tx.execute(
                        "UPDATE saved_searches SET position=?1 WHERE search_id=?2",
                        params![position as i64, item.id],
                    )
                    .map_err(storage_error)?;
                }
            }
            SavedSearchAction::Reorder { ids } => {
                if ids.len() != searches.len() {
                    return Err(AppError::new(
                        "saved_search_missing",
                        "标签收藏已变化，请刷新后排序",
                    ));
                }
                for id in &ids {
                    lookup(*id)?;
                }
                for (position, id) in ids.iter().enumerate() {
                    tx.execute(
                        "UPDATE saved_searches SET position=?1 WHERE search_id=?2",
                        params![position as i64, id],
                    )
                    .map_err(storage_error)?;
                }
            }
            SavedSearchAction::Move { id, direction } => {
                let index = lookup(id)?;
                let next = match direction {
                    MoveDirection::Up => index.saturating_sub(1),
                    MoveDirection::Down => (index + 1).min(searches.len() - 1),
                };
                searches.swap(index, next);
                for (position, item) in searches.iter().enumerate() {
                    tx.execute(
                        "UPDATE saved_searches SET position=?1 WHERE search_id=?2",
                        params![position as i64, item.id],
                    )
                    .map_err(storage_error)?;
                }
            }
        }
        let result = read(&tx)?;
        tx.commit().map_err(storage_error)?;
        Ok(result)
    }
}
