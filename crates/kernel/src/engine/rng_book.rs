//! 随机总账：流闭集消费面、派生种子、建册闸、档面恢复。
//!
//! 契约：
//!
//! - 流名闭集的唯一真源在 L1（`crate::schema::consts::STREAM_NAMES` 六项：
//!   `schedule` / `economy` / `crowd` / `weather` / `space` / `test`）；本模块只给
//!   **只读视图** `stream_names()`，闭集外流名一律 `Err(Error::UnknownStream)`；
//! - `derive_seed(seed, name)` 是纯函数：preimage = `"wsrng|{RNG_DERIVE_VERSION}|{seed}|{name}"`，
//!   取 SHA-256 前 8 字节大端（既有件 `rust/crates/kernel_engine/src/rng_book.rs:34-39`）；
//! - `Book::set_state` 全或无：四键闭合 / 版本相等 / 种子相等 / 每条流 625 个整数且
//!   索引合法 / 档内流名 ⊆ 闭集，任一不过则状态原样不变；
//! - 同 seed 二次建册由**调用方持有的** `Registry` 拦截（无模块级全局登记表、
//!   无模块级可变静态量、无线程局部登记表）。

use std::collections::BTreeMap;

use crate::schema::consts::STREAM_NAMES;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::engine::rng::{Error as SourceError, Mt};

/// 派生版本号。改动会改变所有既有种子下的随机序列。
pub use crate::schema::tuning::RNG_DERIVE_VERSION;

/// rng 分区四键（闭集）：`version` / `seed` / `master` / `streams`。
pub const RNG_STATE_KEYS: [&str; 4] = ["version", "seed", "master", "streams"];

/// 随机总账的错误面：`enum`，不走元组 newtype 构造。
///
/// 因 `BadCount` 带 `f64` 字段，本枚举只实现 `PartialEq`、不实现 `Eq`
/// （规格类型面 :395 的 `Eq` 与 `f64` 字段互斥，实现以 `PartialEq` 为准）。
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Error {
    /// 同 seed 二次建册；`first_site` 是首次登记的 site。
    #[error("seed {seed} already registered at {first_site}")]
    SeedReuse {
        /// 重复登记的种子。
        seed: i64,
        /// 首次登记该种子时的 site 标识。
        first_site: &'static str,
    },
    /// 流名在闭集外。
    #[error("unknown stream name: {0}")]
    UnknownStream(String),
    /// 抽样个数不合（负数或非整数），见 04-世界推演.md:350（D5 裁决）。
    #[error("bad draw count: {n}")]
    BadCount {
        /// 不合的抽样个数。
        n: f64,
    },
    /// 档面形状不合（全或无校验未过），见 04-世界推演.md:393（D5 裁决）。
    #[error("bad rng state: {why}")]
    BadState {
        /// 不合原因（静态说明）。
        why: &'static str,
    },
}

/// 单条随机流（闭集内的具名流）。
#[derive(Clone, Debug)]
pub struct Stream {
    name: String,
    rng: Mt,
}

/// 随机总账：`World` 的字段，无全局登记表。
///
/// `streams` 的键取 `&'static str`（闭集流名的静态性），已打开流名单另用
/// `Vec<&'static str>` 承载，故 `opened_streams()` 能在零 `unsafe` 的前提下返回
/// `&[&str]`。
#[derive(Clone, Debug)]
pub struct Book {
    seed: i64,
    master: Mt,
    streams: BTreeMap<&'static str, Stream>,
    opened: Vec<&'static str>,
}

/// rng 分区档面：四键闭合（`RNG_STATE_KEYS`）。
///
/// 键面闭合由本结构体的四个字段加 `#[serde(deny_unknown_fields)]` 保证：
/// 反序列化时多键即拒、缺键即拒。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// 派生版本号。
    pub version: u32,
    /// 入口种子。
    pub seed: i64,
    /// master 流的状态面（625 个整数）。
    pub master: Vec<u32>,
    /// 各流的状态面（每条 625 个整数），键为流名。
    pub streams: BTreeMap<String, Vec<u32>>,
}

/// 同 seed 二次建册闸：登记簿归调用方持有。
///
/// 规格类型面（:388-392）未给构造函数，故实现取 `Default`（空登记簿）为唯一的
/// 无参构造路径；`Default` 只是构造手段，不新增规格外的行为面。
#[derive(Clone, Debug, Default)]
pub struct Registry {
    seen: BTreeMap<i64, &'static str>,
    books: BTreeMap<i64, Book>,
}

/// 流名闭集的只读视图（真源在 `crate::schema::consts::STREAM_NAMES`）。
///
/// 返回类型是 `&'static [&'static str]`：调用方拿不到任何可变入口。
pub fn stream_names() -> &'static [&'static str] {
    &STREAM_NAMES
}

/// 由 `(seed, name)` 派生流种子：纯函数、无熵源。
///
/// preimage = `"wsrng|{RNG_DERIVE_VERSION}|{seed}|{name}"` 的 UTF-8 字节，
/// 取 SHA-256 前 8 字节大端 ⇒ `u64`；同 `(seed, name)` 恒等（D6 裁决）。
pub fn derive_seed(seed: i64, name: &str) -> u64 {
    // 回退分支不可达：SHA-256 摘要恒 32 字节（无熵源、无外部失败面）。
    derive_seed_checked(seed, name).unwrap_or_default()
}

/// 派生流种子的可失败面（`Book` 内部走这条，失败映射为 `Error::BadState`）。
fn derive_seed_checked(seed: i64, name: &str) -> Result<u64, Error> {
    let mut hasher = Sha256::new();
    hasher.update(preimage(seed, name));
    let digest = hasher.finalize();
    let Some(head) = digest
        .as_slice()
        .get(..8)
        .and_then(|head| <[u8; 8]>::try_from(head).ok())
    else {
        return Err(Error::BadState {
            why: "SHA-256 摘要不足 8 字节",
        });
    };
    Ok(u64::from_be_bytes(head))
}

/// 派生 preimage 的 UTF-8 字节。
fn preimage(seed: i64, name: &str) -> Vec<u8> {
    format!("wsrng|{}|{}|{}", RNG_DERIVE_VERSION, seed, name).into_bytes()
}

/// 闭集内的流名（`'static`）；闭集外返回 `None`。
fn closed_name(name: &str) -> Option<&'static str> {
    STREAM_NAMES
        .iter()
        .copied()
        .find(|candidate| *candidate == name)
}

/// 流的播种种子：派生种子按位重解释为 `i64`（与既有件的位模式逐位同形，
/// 不做数值截断、不改数值）。
fn stream_seed(seed: i64, name: &str) -> Result<i64, Error> {
    let derived = derive_seed_checked(seed, name)?;
    Ok(i64::from_le_bytes(derived.to_le_bytes()))
}

/// 抽样个数的 fail-closed 校验：负数或非整数一律拒（04-世界推演.md:350）。
fn draw_count(n: f64) -> Result<usize, Error> {
    if !n.is_finite() || n < 0.0 || n.fract() != 0.0 {
        return Err(Error::BadCount { n });
    }
    let normalized = if n == 0.0 { 0.0 } else { n };
    let Ok(count) = normalized.to_string().parse::<usize>() else {
        return Err(Error::BadCount { n });
    };
    Ok(count)
}

/// 随机源错误到总账错误的映射（全或无校验的失败面统一是 `BadState`）。
fn state_error(source: &SourceError) -> Error {
    match source {
        SourceError::BadLength { .. } => Error::BadState {
            why: "状态面整数个数不合",
        },
        SourceError::BadIndex { .. } => Error::BadState {
            why: "状态面索引越界",
        },
    }
}

impl Stream {
    /// 流名。
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 取一个 53 位精度浮点。
    pub fn random(&mut self) -> f64 {
        self.rng.random()
    }

    /// 取 n 个浮点；n 为负数或非整数一律 `Err(Error::BadCount { n })`。
    pub fn draw(&mut self, n: f64) -> Result<Vec<f64>, Error> {
        let count = draw_count(n)?;
        Ok(self.rng.draw(count))
    }

    /// 导出该流的 625 个整数。
    pub fn get_state(&self) -> Vec<u32> {
        self.rng.get_state()
    }

    /// 恢复该流的 625 个整数；长度 / 索引不合即 `Err`。
    pub fn set_state(&mut self, raw: &[u32]) -> Result<(), Error> {
        self.rng.set_state(raw).map_err(|err| state_error(&err))
    }
}

impl Book {
    /// 建册（纯构造；同 seed 二次建册由 `Registry` 拦截）。
    pub fn new(seed: i64) -> Self {
        Self {
            seed,
            master: Mt::from_seed(seed),
            streams: BTreeMap::new(),
            opened: Vec::new(),
        }
    }

    /// 入口种子。
    pub fn seed(&self) -> i64 {
        self.seed
    }

    /// 取（必要时创建）一条流；闭集外流名一律 `Err(Error::UnknownStream)`。
    pub fn stream(&mut self, name: &str) -> Result<&mut Stream, Error> {
        let Some(key) = closed_name(name) else {
            return Err(Error::UnknownStream(String::from(name)));
        };
        if !self.streams.contains_key(key) {
            let rng = Mt::from_seed(stream_seed(self.seed, key)?);
            self.streams.insert(
                key,
                Stream {
                    name: String::from(key),
                    rng,
                },
            );
            self.opened.push(key);
        }
        let Some(stream) = self.streams.get_mut(key) else {
            return Err(Error::BadState {
                why: "流表与已打开流表不一致",
            });
        };
        Ok(stream)
    }

    /// 已打开的流名（实例面；与 `stream_names()` 不得混名）。
    pub fn opened_streams(&self) -> &[&str] {
        self.opened.as_slice()
    }

    /// 从指定流抽样 n 个浮点；n 为负数或非整数一律 `Err(Error::BadCount { n })`。
    pub fn draw(&mut self, name: &str, n: f64) -> Result<Vec<f64>, Error> {
        let count = draw_count(n)?;
        let stream = self.stream(name)?;
        Ok(stream.rng.draw(count))
    }

    /// 导出档面。
    pub fn get_state(&self) -> State {
        let streams = self
            .streams
            .iter()
            .map(|(name, stream)| (String::from(*name), stream.get_state()))
            .collect();
        State {
            version: RNG_DERIVE_VERSION,
            seed: self.seed,
            master: self.master.get_state(),
            streams,
        }
    }

    /// 恢复档面（全或无）。
    ///
    /// 校验项：四键闭合（由 `State` 的类型与 `deny_unknown_fields` 保证）、
    /// 版本相等、种子相等（跨种子续流直接拒）、档内流名 ⊆ 闭集、
    /// 每条流 625 个整数且索引合法。任一项不过则状态原样不变。
    pub fn set_state(&mut self, state: &State) -> Result<(), Error> {
        if state.version != RNG_DERIVE_VERSION {
            return Err(Error::BadState {
                why: "rng 分区版本号不符",
            });
        }
        if state.seed != self.seed {
            return Err(Error::BadState {
                why: "跨种子续流禁：档 seed 与本体 seed 不符",
            });
        }
        for name in state.streams.keys() {
            if closed_name(name).is_none() {
                return Err(Error::UnknownStream(name.clone()));
            }
        }

        // 先全部校验，再统一落地（全或无）。
        let mut master = self.master.clone();
        master
            .set_state(&state.master)
            .map_err(|err| state_error(&err))?;

        let mut streams: BTreeMap<&'static str, Stream> = BTreeMap::new();
        for (name, raw) in &state.streams {
            let Some(key) = closed_name(name) else {
                return Err(Error::UnknownStream(name.clone()));
            };
            let mut rng = Mt::from_seed(stream_seed(self.seed, key)?);
            rng.set_state(raw).map_err(|err| state_error(&err))?;
            streams.insert(
                key,
                Stream {
                    name: String::from(key),
                    rng,
                },
            );
        }

        self.master = master;
        self.streams = streams;
        self.opened = self.streams.keys().copied().collect();
        Ok(())
    }
}

impl Registry {
    /// 登记一个 seed；同 seed 二次登记 ⇒ `Err(Error::SeedReuse { .. })`。
    ///
    /// `first_site` 是首次登记该 seed 时的 `site`。
    pub fn register(&mut self, seed: i64, site: &'static str) -> Result<&mut Book, Error> {
        if let Some(first_site) = self.seen.get(&seed) {
            return Err(Error::SeedReuse { seed, first_site });
        }
        self.seen.insert(seed, site);
        self.books.insert(seed, Book::new(seed));
        let Some(book) = self.books.get_mut(&seed) else {
            return Err(Error::BadState {
                why: "登记簿与总账表不一致",
            });
        };
        Ok(book)
    }

    /// 取已登记的 seed 对应的总账。
    pub fn get(&mut self, seed: i64) -> Option<&mut Book> {
        self.books.get_mut(&seed)
    }

    /// 清空登记簿（测试面）。
    pub fn reset_for_tests(&mut self) {
        self.seen.clear();
        self.books.clear();
    }
}
