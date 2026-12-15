//! 规则层：规则两类返回语义（成立 / 不成立）+ 失败面 [`crate::error::Error::RuleKind`]。
//!
//! 三条硬纪律：
//!
//! - **两类返回语义互斥且穷尽**：规则判定只有 [`Verdict::Holds`] / [`Verdict::Fails`] 两个出口
//!   （闭集由 `kernel_schema::wire_closed_set!` 展开，`ALL.len() == 2`），**不另立错误枚举**；
//!   判定「不成立」是返回值，不是 `Err`。
//! - **规则名是闭集字面**：[`Rule::name`] 与 [`Registry::register`] 的 `name` 都是 `&'static str`，
//!   不是动词词表——规则类别以类型 / 闭集承载，词面不构成第二套分类
//!   （`05-涌现叙事与小说构造.md:263` 的同一条纪律）。
//! - **错误面唯一**：失败出口只有 [`crate::error::Error::RuleKind`]（`02-crate与目标文件.md:561`）。

use kernel_schema::wire_closed_set;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, Why};

wire_closed_set!(Verdict {
    Holds => "holds",
    Fails => "fails",
});

/// 规则判定体：只读载荷，产出两类返回语义之一。
///
/// 纯函数指针类型（不是 `Box<dyn Fn>`）：规则表在注册期定型，不装箱
/// （`RUST-FEATURES.md`「刻意不用」表：静态分派优先）。
pub type Body = fn(&Value) -> Verdict;

/// 一条已注册的规则：名字（闭集字面）+ 声明返回类型 + 判定体。
#[derive(Clone, Debug)]
pub struct Rule {
    name: &'static str,
    returns: Verdict,
    body: Body,
}

impl Rule {
    /// 规则名（`&'static str`，不是 `String`）。
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// 声明返回类型（两类返回语义之一）。
    #[must_use]
    pub const fn returns(&self) -> Verdict {
        self.returns
    }

    /// 判定一次：返回「成立」或「不成立」，不返回 `Err`。
    #[must_use]
    pub fn judge(&self, payload: &Value) -> Verdict {
        (self.body)(payload)
    }
}

/// 规则注册表：规则名的唯一登记处。
///
/// 字段私有 + 只给访问器（可见性纪律 `02-crate与目标文件.md:16`）；不持全局状态。
#[derive(Clone, Debug, Default)]
pub struct Registry {
    rules: Vec<Rule>,
    locked: bool,
}

impl Registry {
    /// 空注册表（未锁定）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册一条规则：声明返回类型须落在两类返回语义的闭集里。
    ///
    /// 失败分支（[`Why`] 三变体各自的入口在这里与 [`Registry::judge`]）：
    ///
    /// - 注册表已锁定 ⇒ `RegistryLocked { name }`；
    /// - `returns` 不是 `"holds"` / `"fails"` ⇒ `WrongReturnType { name }`。
    pub fn register(
        &mut self,
        name: &'static str,
        returns: &'static str,
        body: Body,
    ) -> Result<(), Error> {
        if self.locked {
            return Err(Error::RuleKind {
                name,
                why: Why::RegistryLocked { name },
            });
        }
        // let-else 早退：声明返回类型不在闭集里即失败（同因不折叠成泛化变体）。
        let Ok(returns) = Verdict::try_from(returns) else {
            return Err(Error::RuleKind {
                name,
                why: Why::WrongReturnType { name },
            });
        };
        // 同名重注册 = 改注册项：先移除旧项再追加，避免同一名字出现两条判定体。
        self.rules.retain(|rule| rule.name != name);
        self.rules.push(Rule {
            name,
            returns,
            body,
        });
        Ok(())
    }

    /// 锁定注册表：此后 [`Registry::register`] 一律 `RegistryLocked`。
    pub fn lock(&mut self) {
        self.locked = true;
    }

    /// 注册表是否已锁定。
    #[must_use]
    pub const fn locked(&self) -> bool {
        self.locked
    }

    /// 已注册规则数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// 注册表是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// 判定一条规则：只读载荷，返回两类返回语义之一。
    ///
    /// 未注册的规则名 ⇒ `UnknownKind { name }`（判定不成立不走 `Err`，走返回值）。
    pub fn judge(&self, name: &'static str, payload: &Value) -> Result<Verdict, Error> {
        // let-else 早退：规则名不在注册表里即失败。
        let Some(rule) = self.rules.iter().find(|rule| rule.name == name) else {
            return Err(Error::RuleKind {
                name,
                why: Why::UnknownKind { name },
            });
        };
        Ok(rule.judge(payload))
    }
}

#[cfg(test)]
mod tests {
    use super::{Body, Registry, Verdict};
    use crate::error::{Error, Why};
    use serde_json::json;
    use support::assert_matches;

    /// 成立规则：载荷里的 `ok` 为 `true`。
    fn ok_body(payload: &serde_json::Value) -> Verdict {
        if payload.get("ok").and_then(serde_json::Value::as_bool) == Some(true) {
            Verdict::Holds
        } else {
            Verdict::Fails
        }
    }

    /// 永不成立的规则：验证「不成立」是正常返回值、不是 `Err`。
    fn never_body(_payload: &serde_json::Value) -> Verdict {
        Verdict::Fails
    }

    fn body_of() -> Body {
        ok_body
    }

    #[test]
    fn two_outcomes_are_mutually_exclusive_and_exhaustive() {
        assert_eq!(Verdict::ALL.len(), 2);
        assert_eq!(Verdict::WIRE, &["holds", "fails"][..]);
        for verdict in Verdict::ALL {
            // 穷尽 `match`：新增第三个变体时本处编译不过。
            let described = match verdict {
                Verdict::Holds => "成立",
                Verdict::Fails => "不成立",
            };
            assert!(!described.is_empty());
        }
    }

    #[test]
    fn holds_and_fails_are_both_normal_returns() {
        let mut registry = Registry::new();
        let registered = registry.register("ok", "holds", body_of());
        assert!(registered.is_ok(), "合法注册必须成功");

        assert_eq!(
            registry.judge("ok", &json!({"ok": true})).ok(),
            Some(Verdict::Holds)
        );
        assert_eq!(
            registry.judge("ok", &json!({"ok": false})).ok(),
            Some(Verdict::Fails)
        );
    }

    #[test]
    fn unknown_kind_is_reachable() {
        let registry = Registry::new();
        assert_matches!(
            registry.judge("missing", &json!({})),
            Err(Error::RuleKind {
                name: "missing",
                why: Why::UnknownKind { .. },
            })
        );
    }

    #[test]
    fn registry_locked_is_reachable() {
        let mut registry = Registry::new();
        registry.lock();
        assert!(registry.locked());
        assert_matches!(
            registry.register("late", "holds", body_of()),
            Err(Error::RuleKind {
                name: "late",
                why: Why::RegistryLocked { .. },
            })
        );
    }

    #[test]
    fn wrong_return_type_is_reachable() {
        let mut registry = Registry::new();
        // 声明返回类型不在两类返回语义的闭集里 ⇒ 注册被拒。
        assert_matches!(
            registry.register("scored", "score", never_body),
            Err(Error::RuleKind {
                name: "scored",
                why: Why::WrongReturnType { .. },
            })
        );
        assert!(registry.is_empty(), "被拒的注册不得留下半条规则");
    }

    #[test]
    fn re_register_replaces_the_old_body() {
        let mut registry = Registry::new();
        let first = registry.register("flip", "holds", body_of());
        assert!(first.is_ok());
        let second = registry.register("flip", "fails", never_body);
        assert!(second.is_ok());
        assert_eq!(registry.len(), 1, "同名重注册不得留下两条判定体");
        assert_eq!(
            registry.judge("flip", &json!({"ok": true})).ok(),
            Some(Verdict::Fails)
        );
    }
}
