//! 画面层的只读世界可见帧：帧 DTO、十二时辰闭集与只读包装。
//!
//! 命名纪律：`phase` 字段的类型是 `Hour`（`rename_ledger.json` 的 `Phase → Hour` 映射，
//! 契约表 `:34` / `:516` 同名；规格正文那一处 `Phase` 是笔误）。
//!
//! 时辰换算只此一处：`start_hour` 与 `common_name` 都落在本文件，`kernel_engine` 不得
//! 复制第二份十二时辰表。

use serde::{Deserialize, Serialize};

// 十二时辰闭集：变体名 ASCII（`Zi` / `Chou` / …），落盘串为既有中文时辰名。
//
// 闭集由 `crate::wire_closed_set!` 从**一张表**展开（变体 + 落盘串 + `ALL` + `WIRE` +
// `as_str` + `TryFrom<&str>`）：表外时辰串在读侧即拒，写侧不可能造出第四种时辰。
crate::wire_closed_set!(Hour {
    Zi => "子时",
    Chou => "丑时",
    Yin => "寅时",
    Mao => "卯时",
    Chen => "辰时",
    Si => "巳时",
    Wu => "午时",
    Wei => "未时",
    Shen => "申时",
    You => "酉时",
    Xu => "戌时",
    Hai => "亥时",
});

impl Hour {
    /// 该时辰的起始小时（归一到 `[0, 24)` 的 `f64`）。
    ///
    /// 由变体序 `i`（闭集表序，`Zi` 为 0）按 `(23 + 2 * i) % 24` **导出**：子时起于
    /// 23 点、鸡鸣起于 1 点，此后每时辰进 2 点。这里**不落十二时辰小时数表**——表只
    /// 能是这条算式，时辰顺序变了则小时数随之变。
    ///
    /// `u32 → f64` 的转换在值域 `0..=23` 上精确（不是截断，故用 `f64::from` 也不用 `as`）。
    /// 函数**不是 `const fn`**：`f64::from` 在 1.99 尚未 const 稳定，且本函数无 const 上下文调用者。
    pub fn start_hour(self) -> f64 {
        let hours = (23 + 2 * self.ordinal()) % 24;
        f64::from(hours)
    }

    /// 该时辰的俗名（十二时辰各有其一，进 `text` 的描述句）。
    ///
    /// 俗名与时辰一一对应：夜半 / 鸡鸣 / 平旦 / 日出 / 食时 / 隅中 / 日中 / 日昳 /
    /// 晡时 / 日入 / 黄昏 / 人定。
    pub const fn common_name(self) -> &'static str {
        match self {
            Hour::Zi => "夜半",
            Hour::Chou => "鸡鸣",
            Hour::Yin => "平旦",
            Hour::Mao => "日出",
            Hour::Chen => "食时",
            Hour::Si => "隅中",
            Hour::Wu => "日中",
            Hour::Wei => "日昳",
            Hour::Shen => "晡时",
            Hour::You => "日入",
            Hour::Xu => "黄昏",
            Hour::Hai => "人定",
        }
    }

    /// 变体序（`0` 起）：闭集表序，是本文件唯一的序位来源。
    const fn ordinal(self) -> u32 {
        match self {
            Hour::Zi => 0,
            Hour::Chou => 1,
            Hour::Yin => 2,
            Hour::Mao => 3,
            Hour::Chen => 4,
            Hour::Si => 5,
            Hour::Wu => 6,
            Hour::Wei => 7,
            Hour::Shen => 8,
            Hour::You => 9,
            Hour::Xu => 10,
            Hour::Hai => 11,
        }
    }
}

/// 画面层的只读世界可见帧：五键 DTO。
///
/// 多余键在反序列化期即拒（`deny_unknown_fields`）——帧是只读视图，不是可扩展记录。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// 归一到 `[0, 24)` 的小时数。
    pub hour: f64,
    /// 天光强度，落盘落在 `0..1`。
    pub daylight: f64,
    /// 十二时辰。
    pub phase: Hour,
    /// 是否夜间。
    pub night: bool,
    /// 时辰 + 明暗 + 目力提示的一句话描述。
    pub text: String,
}

/// 只读容器：只进不出的值包装。
///
/// 类型名即禁令——画面层字段不得被读成叙事事实：`adapter` 无法把它的内容塞进 `events`。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Only<T>(T);

impl<T> Only<T> {
    /// 唯一构造入口：把值装进只读容器。
    pub fn new(inner: T) -> Self {
        Self(inner)
    }
}

impl<T> std::ops::Deref for Only<T> {
    type Target = T;

    /// 只读访问：只能拿到 `&T`，没有任何 `&mut T` 路径。
    fn deref(&self) -> &T {
        &self.0
    }
}
