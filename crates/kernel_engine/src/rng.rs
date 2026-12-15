//! Python 兼容的 MT19937 随机源。
//!
//! 契约：
//!
//! - `init_by_array` 逐行移植 CPython `random.Random(int)` 的播种路径：整数 seed
//!   拆成 32 位小端字数组后播种（对照既有件 `rust/crates/kernel_engine/src/rng.rs:16-145`）；
//! - `next_u32` 走标准 MT19937 回火；
//! - `random()` 返回 53 位精度浮点：
//!   `(a >> 5) * 67108864.0 + (b >> 6)` / `9007199254740992.0`；
//! - `get_state` / `set_state` 导出与恢复 625 个整数（624 个状态字 + 1 个索引），
//!   与既有存档逐位对应。
//!
//! **禁用第三方 MT19937 crate**：其 `Mt::new` 的状态布局与 CPython 不同，换它会让
//! 既有存档的随机序列漂移（02-crate与目标文件.md:515；判据：该 crate 名在本目录
//! 的源码中命中数为 0）。本模块只依赖 `std`（`sha2` 只在 `rng_book` 用）。

/// 状态字个数（状态数组的维）：定义点已迁入 `kernel_schema::tuning`，本模块只 `use`。
use kernel_schema::tuning::N;

/// 状态面整数个数：624 个状态字 + 1 个索引 = 625。
///
/// 保留 `pub`：既有引用路径 `kernel_engine::rng::RNG_STATE_INTS` 不变。
pub const RNG_STATE_INTS: usize = N + 1;

/// 回火的混合参数 `M`：定义点已迁入 `kernel_schema::tuning`，本模块只 `use`。
use kernel_schema::tuning::M;

/// 矩阵 A 常量。
const MATRIX_A: u32 = 0x9908_b0df;

/// 高位掩码。
const UPPER_MASK: u32 = 0x8000_0000;

/// 低位掩码。
const LOWER_MASK: u32 = 0x7fff_ffff;

/// 与 CPython `random.Random` 比特一致的 32 位 MT19937。
///
/// 字段私有：构造只经 `from_seed` / `from_key` 的播种路径，状态面只经
/// `get_state` / `set_state` 出入（规格 §3 `rng.rs` 类型面 :302-307）。
#[derive(Clone, Debug)]
pub struct Mt {
    state: [u32; N],
    index: usize,
}

/// 状态面形状不合（长度 / 索引越界）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// 状态整数个数不是 `RNG_STATE_INTS`。
    #[error("state must hold {} ints, got {got}", RNG_STATE_INTS)]
    BadLength {
        /// 实际拿到的整数个数。
        got: usize,
    },
    /// 状态索引越界（合法区间 `0..=624`）。
    #[error("state index {index} out of range")]
    BadIndex {
        /// 越界的索引值。
        index: usize,
    },
}

impl Mt {
    /// 用整数 seed 构造，等价 `random.Random(seed)`（CPython `init_by_array`）。
    ///
    /// 负 seed 按二进制补码的低位解释（与 CPython `PyLong_AsUnsignedLongMask`
    /// 在 64 位平台上的行为一致）；`seed == 0` 走单字 `[0]`。
    pub fn from_seed(seed: i64) -> Self {
        let words = seed_to_key(seed);
        Self::from_key(&words)
    }

    /// 用 32 位字数组播种，等价 CPython `init_by_array`。
    ///
    /// 空数组按单字 `[0]` 处理（CPython 的 seed 路径至少给出一个字）。
    pub fn from_key(key: &[u32]) -> Self {
        const ZERO_KEY: [u32; 1] = [0];
        let key: &[u32] = if key.is_empty() { &ZERO_KEY } else { key };

        let mut mt = [0u32; N];
        // init_genrand(19650218)
        mt[0] = 19650218;
        // `iu` 是循环下标 `i` 的 u32 影子：CPython 的算式里 `i` 与 `j` 以 32 位
        let mut iu: u32 = 1;
        for i in 1..N {
            let prev = mt[i - 1];
            mt[i] = 1812433253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(iu);
            iu = iu.wrapping_add(1);
        }

        // init_by_array
        let mut i = 1usize;
        let mut j = 0usize;
        let mut iu: u32 = 1;
        let mut ju: u32 = 0;
        let k = N.max(key.len());
        for _ in 0..k {
            let prev = mt[i - 1];
            let mixed = (prev ^ (prev >> 30)).wrapping_mul(1664525);
            mt[i] = (mt[i] ^ mixed).wrapping_add(key[j]).wrapping_add(ju);
            i += 1;
            j += 1;
            iu = iu.wrapping_add(1);
            ju = ju.wrapping_add(1);
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
                iu = 1;
            }
            if j >= key.len() {
                j = 0;
                ju = 0;
            }
        }
        for _ in 0..N - 1 {
            let prev = mt[i - 1];
            let mixed = (prev ^ (prev >> 30)).wrapping_mul(1566083941);
            mt[i] = (mt[i] ^ mixed).wrapping_sub(iu);
            i += 1;
            iu = iu.wrapping_add(1);
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
                iu = 1;
            }
        }
        mt[0] = 0x8000_0000;
        Self {
            state: mt,
            index: N, // 强制首次取值时先 twist
        }
    }

    /// 标准 MT19937 回火，返回 32 位。
    pub fn next_u32(&mut self) -> u32 {
        if self.index >= N {
            self.twist();
        }
        let mut y = self.state[self.index];
        self.index += 1;

        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }

    /// 回火（twist）：把状态数组整体重生成一轮。
    fn twist(&mut self) {
        for i in 0..N {
            let x = (self.state[i] & UPPER_MASK) | (self.state[(i + 1) % N] & LOWER_MASK);
            let mut xa = x >> 1;
            if x & 1 != 0 {
                xa ^= MATRIX_A;
            }
            self.state[i] = self.state[(i + M) % N] ^ xa;
        }
        self.index = 0;
    }

    /// 等价 `random.Random.random()`：53 位精度浮点。
    pub fn random(&mut self) -> f64 {
        let a = f64::from(self.next_u32() >> 5);
        let b = f64::from(self.next_u32() >> 6);
        (a * 67_108_864.0 + b) / 9_007_199_254_740_992.0
    }

    /// `random()` 的 n 次抽样。
    pub fn draw(&mut self, n: usize) -> Vec<f64> {
        (0..n).map(|_| self.random()).collect()
    }

    /// 导出状态：`[state[0..624], index]`，共 625 个整数（末位是索引）。
    pub fn get_state(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(RNG_STATE_INTS);
        out.extend_from_slice(&self.state);
        out.push(index_u32(self.index));
        out
    }

    /// 从 625 个整数恢复状态；长度 / 索引不合即 `Err`。
    pub fn set_state(&mut self, raw: &[u32]) -> Result<(), Error> {
        if raw.len() != RNG_STATE_INTS {
            return Err(Error::BadLength { got: raw.len() });
        }
        let Ok(index) = usize::try_from(raw[N]) else {
            // u32 → usize 在本 crate 支持的目标平台上恒可行（32 位与 64 位 usize
            // 均容纳整个 u32 区间）；此分支只为类型转换的完备性。
            return Err(Error::BadIndex { index: usize::MAX });
        };
        if index > N {
            return Err(Error::BadIndex { index });
        }
        self.state.copy_from_slice(&raw[..N]);
        self.index = index;
        Ok(())
    }
}

/// 把整数 seed 拆成 CPython 用的 32 位字数组。
///
/// 正数按小端拆；负数按补码的低 32 位起按小端拆（与 CPython
/// `PyLong_AsUnsignedLongMask` 在 64 位平台一致）；`seed == 0` 走单字 `[0]`。
fn seed_to_key(seed: i64) -> Vec<u32> {
    let mut rest = seed.cast_unsigned();
    if rest == 0 {
        return vec![0];
    }
    let mut out = Vec::new();
    while rest > 0 {
        let bytes = rest.to_le_bytes();
        out.push(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
        rest >>= 32;
    }
    out
}

/// 下标转 u32（`index` 恒 ≤ `N`，转换无损）。
fn index_u32(index: usize) -> u32 {
    // 回退分支不可达：`index` 的取值域是 `0..=N`（见 `set_state` 的长度闸）。
    u32::try_from(index).unwrap_or(u32::MAX)
}
