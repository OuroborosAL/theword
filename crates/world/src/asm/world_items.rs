//! `world` 子模块：具名物品与所有权（创建 / 查询 / 转移 / 移动 / 上锁）。

use super::*;

impl World {
    // —— 具名物品 / 所有权 ——

    /// 创建具名物品并持久化到 `item/<id>`。
    pub fn create_item(
        &mut self,
        id: &str,
        name: &str,
        owner: Option<&str>,
        location: Option<&str>,
        locked: bool,
        tags: &[String],
    ) -> Result<(), Error> {
        let id = id.trim();
        let name = name.trim();
        if id.is_empty() || name.is_empty() {
            return Err(Error::Config);
        }
        let payload = serde_json::json!({
            "id": id,
            "name": name,
            "owner": owner,
            "location": location,
            "locked": locked,
            "tags": tags,
        });
        self.store
            .write_entry(&format!("item/{id}"), &payload, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 读取单件物品信息（`item/<id>`）。
    pub fn item_info(&mut self, id: &str) -> Option<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("item/{id}"))
            .map(|entry| entry.value.clone())
    }

    /// 按前缀枚举某个角色当前持有的全部具名物品。
    pub fn items_of(&mut self, owner: &str) -> Vec<serde_json::Value> {
        self.store
            .state_mut()
            .entries_with_prefix("item/")
            .into_iter()
            .filter_map(|(_, entry)| {
                let item_owner = entry.value.get("owner").and_then(serde_json::Value::as_str);
                (item_owner == Some(owner)).then_some(entry.value)
            })
            .collect()
    }

    /// 转移具名物品所有权（若物品已上锁则拒绝）。
    pub fn transfer_item(&mut self, id: &str, to_owner: &str) -> Result<(), Error> {
        let to_owner = to_owner.trim();
        if to_owner.is_empty() {
            return Err(Error::Config);
        }
        let Some(mut item) = self.item_info(id) else {
            return Err(Error::Config);
        };
        let Some(obj) = item.as_object_mut() else {
            return Err(Error::Config);
        };
        if obj.get("locked").and_then(serde_json::Value::as_bool) == Some(true) {
            return Err(Error::Config);
        }
        obj.insert("owner".to_string(), serde_json::Value::from(to_owner));
        self.store
            .write_entry(&format!("item/{id}"), &item, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 移动具名物品至新地点（若物品已上锁或地点不在册则拒绝）。
    pub fn move_item(&mut self, id: &str, location: &str) -> Result<(), Error> {
        if self.place_cell(location).is_none() {
            return Err(Error::Config);
        }
        let Some(mut item) = self.item_info(id) else {
            return Err(Error::Config);
        };
        let Some(obj) = item.as_object_mut() else {
            return Err(Error::Config);
        };
        if obj.get("locked").and_then(serde_json::Value::as_bool) == Some(true) {
            return Err(Error::Config);
        }
        obj.insert("location".to_string(), serde_json::Value::from(location));
        self.store
            .write_entry(&format!("item/{id}"), &item, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 设置具名物品的上锁状态。
    pub fn set_item_locked(&mut self, id: &str, locked: bool) -> Result<(), Error> {
        let Some(mut item) = self.item_info(id) else {
            return Err(Error::Config);
        };
        let Some(obj) = item.as_object_mut() else {
            return Err(Error::Config);
        };
        obj.insert("locked".to_string(), serde_json::Value::Bool(locked));
        self.store
            .write_entry(&format!("item/{id}"), &item, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }
}
