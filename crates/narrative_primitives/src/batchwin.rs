//! `narrative_primitives::batchwin` —— 批窗分组纯核 / 出站 schema / 回包行对齐。
//!
//! 本模块零 IO、零状态、零账本：输入是调用方的行值与 `serde_json::Value`，输出是分组
//! 切片、schema 面与行值表；本 crate 不定义错误枚举（五类拒收以 `None` 表达）。

use serde_json::{Map, Value, json};

/// 批窗分组纯核：按箱序切成组，每组至多 `cap` 箱；组序 = 箱序，组内保序。
///
/// `cap = 0` 时宽度取 1（不产生空组；参照 `decon/batchwin.py:32` 的 `max(1, …)` 口径）；
/// 空输入返回空组表。宽度只由本函数的 `cap` 决定（批窗派发侧的云档上限归 L6 配置面，
/// 本 crate 不读环境变量）。
pub fn window_groups<T>(boxes: &[T], cap: usize) -> Vec<&[T]> {
    let width = cap.max(1);
    boxes.chunks(width).collect()
}

/// 回包闭合面单源：构造「按箱号对齐」的出站 schema。
///
/// `rows_by_box` 是定长数组（`minItems` = `maxItems` = `max(1, cap)`，长度面由 `cap` 定）；
/// 每件的属性面是整数键 `i` 加上 `extra_props` 给出的附加键（`extra_props` 不是对象时按
/// 空对象处理）；`required` 是附加必填键（`i` 恒在其中）。整体是闭集 schema：根与
/// `rows_by_box` 的每件都 `additionalProperties: false`。
pub fn rows_by_box_schema(extra_props: &Value, required: &[&str], cap: usize) -> Value {
    let width = cap.max(1);
    let mut props = Map::new();
    props.insert("i".to_string(), json!({ "type": "integer" }));
    if let Some(extra) = extra_props.as_object() {
        for (key, schema) in extra {
            props.insert(key.clone(), schema.clone());
        }
    }
    let mut required_keys: Vec<Value> = vec![Value::String("i".to_string())];
    for key in required {
        required_keys.push(Value::String((*key).to_string()));
    }
    json!({
        "type": "object",
        "properties": {
            "rows_by_box": {
                "type": "array",
                "minItems": width,
                "maxItems": width,
                "items": {
                    "type": "object",
                    "properties": props,
                    "required": required_keys,
                    "additionalProperties": false
                }
            }
        },
        "required": ["rows_by_box"],
        "additionalProperties": false
    })
}

/// 回包行对齐：按 `i` 取回逐行子对象表（序 `0..n-1`）。
///
/// 五类拒收一律 `None`：形状不对（不是对象 / `rows_by_box` 不是数组）、非对象行、
/// `i` 不是整数、`i` 越界、`i` 重复；另加「缺行」（`0..n-1` 未被铺满）。
pub fn take_rows(obj: &Value, n: usize) -> Option<Vec<Value>> {
    let rows = obj.as_object()?.get("rows_by_box")?.as_array()?;
    let mut slots: Vec<Option<Value>> = (0..n).map(|_| None).collect();
    for row in rows {
        let entry = row.as_object()?;
        let index = entry.get("i")?.as_u64()?;
        let index = usize::try_from(index).ok()?;
        let slot = slots.get_mut(index)?;
        if slot.is_some() {
            return None;
        }
        *slot = Some(row.clone());
    }
    if slots.iter().any(Option::is_none) {
        return None;
    }
    Some(slots.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    #![expect(clippy::expect_used, reason = "测试")]

    use super::*;
    use serde_json::json;

    /// 构造一行回包（`i` + 附加键）。
    fn row(index: u64, summary: &str) -> Value {
        json!({ "i": index, "summary": summary })
    }

    #[test]
    fn groups_keep_box_order_and_width() {
        let boxes = [0u8, 1, 2, 3, 4];
        let groups = window_groups(&boxes, 2);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0], &[0u8, 1][..]);
        assert_eq!(groups[1], &[2u8, 3][..]);
        assert_eq!(groups[2], &[4u8][..]);
        for group in &groups {
            assert!(group.len() <= 2);
        }
    }

    #[test]
    fn empty_input_yields_empty_group_table() {
        let empty: [u8; 0] = [];
        assert!(window_groups(&empty, 4).is_empty());
    }

    #[test]
    fn zero_cap_still_groups_without_empty_group() {
        let boxes = [0u8, 1, 2];
        let groups = window_groups(&boxes, 0);
        assert_eq!(groups.len(), 3);
        for group in &groups {
            assert_eq!(group.len(), 1);
        }
    }

    #[test]
    fn schema_fixes_length_face_and_carries_extra_keys() {
        let schema =
            rows_by_box_schema(&json!({ "summary": { "type": "string" } }), &["summary"], 2);
        let rows = schema
            .get("properties")
            .and_then(|props| props.get("rows_by_box"))
            .expect("schema 根含 rows_by_box");
        assert_eq!(rows.get("minItems").and_then(Value::as_u64), Some(2));
        assert_eq!(rows.get("maxItems").and_then(Value::as_u64), Some(2));
        let items = rows.get("items").expect("rows_by_box 含 items");
        let props = items.get("properties").expect("items 含 properties");
        assert_eq!(
            props
                .get("i")
                .and_then(|i| i.get("type"))
                .and_then(Value::as_str),
            Some("integer")
        );
        assert!(props.get("summary").is_some());
        let required = items
            .get("required")
            .and_then(Value::as_array)
            .expect("items 含 required");
        assert!(required.iter().any(|key| key.as_str() == Some("i")));
        assert!(required.iter().any(|key| key.as_str() == Some("summary")));
    }

    #[test]
    fn take_rows_aligns_by_index() {
        let obj = json!({ "rows_by_box": [row(1, "b"), row(0, "a")] });
        let rows = take_rows(&obj, 2).expect("两行齐备");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].get("summary").and_then(Value::as_str), Some("a"));
        assert_eq!(rows[1].get("summary").and_then(Value::as_str), Some("b"));
    }

    #[test]
    fn take_rows_rejects_five_shapes() {
        assert!(take_rows(&json!([]), 1).is_none(), "根不是对象");
        assert!(
            take_rows(&json!({ "rows_by_box": "not-a-list" }), 1).is_none(),
            "rows_by_box 不是数组"
        );
        assert!(
            take_rows(&json!({ "rows_by_box": ["not-an-object"] }), 1).is_none(),
            "行不是对象"
        );
        assert!(
            take_rows(&json!({ "rows_by_box": [{ "i": 1 }] }), 1).is_none(),
            "i 越界"
        );
        assert!(
            take_rows(&json!({ "rows_by_box": [{ "i": 0 }, { "i": 0 }] }), 2).is_none(),
            "i 重复"
        );
        assert!(
            take_rows(&json!({ "rows_by_box": [{ "i": 0 }] }), 2).is_none(),
            "缺行"
        );
        assert!(
            take_rows(&json!({ "rows_by_box": [{ "i": "0" }] }), 1).is_none(),
            "i 不是整数"
        );
    }
}
