//! 契约单源：十三类原子闭集、值类型、canonical JSON、帧 DTO、素材包契约、判定端口。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![deny(missing_docs)]

// consts → error → model → value → frame → cache → material_pack → chat_json → port
// → schema_actor → schema_af → fsio。声明顺序即依赖方向，不靠编译顺序侥幸。
pub mod cache;
pub mod chat_json;
pub mod consts;
pub mod error;
pub mod frame;
pub mod fsio;
pub mod material_pack;
pub mod model;
pub mod port;
pub mod schema_actor;
pub mod schema_af;
pub mod tuning;
pub mod value;

// 显式再导出清单（禁通配再导出：不得写 `pub use <模块>::*` 形态）。
//
// 登记口径：规格 §1.3「公开面」表逐项 + 总纲逐字要求的 `pub use model::Digest;`；
// 同名者只登记一次——短名归本 crate 的契约主面，同名异物的另一处走全路径：
// `port::Kind` / `port::Class` / `port::Reply`（端口面同名件）与 `chat_json::Error` /
// `material_pack::Error`（模块级错误面）均走全路径；根短名 `Error` 归 crate 级错误根
// `error::Error`（契约表 01 表一 `kernel_schema` 行：跨 crate 公共错误面只有
// `kernel_schema::error::Error` 与 `kernel_schema::port::Loud` 两个），
// `port::Error`（根 trait）只走全路径 `kernel_schema::port::Error`。
pub use cache::cache_key;
pub use chat_json::{Reply, Usage, assert_atoms};
pub use consts::{Axis, Bond, Domain, Model, Sort, Type};
pub use error::Error;
pub use frame::{Frame, Hour, Only};
pub use fsio::{atomic_write_text, contained, safe_dir, safe_name, safe_path};
pub use material_pack::Pack;
pub use model::{Body, Class, Digest, Kind, Mask, Turn};
pub use port::{Ask, Ctx, Entry, Exit, Loud, Note, Port, Request, Sink};
pub use value::canonical_json;

// `tuning` 的公开面按**全路径**登记：`kernel_schema::tuning::<常量名>`（全仓裸数值可调项的
//
// 刻意**不**在 crate 根做 `pub use tuning::…` 再导出：根短名归契约主面（`Digest` / `Kind` /
// `Error` / `Frame` …），而可调项里有 `N` / `M` / `B` / `LO` / `HI` / `EPS` / `VERSION` 一类
// 通用短名，上提到根会与根短名争夺命名位；`pub use tuning::*` 通配再导出同禁。
