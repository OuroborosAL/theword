//! 天气推进：强度曲线、五档文案、室内掩码（L3「空间/光/天气」子层）。
//!
//! 口径说明（实现期裁决，均有出处）：

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::TAU;
use std::path::PathBuf;

use kernel::engine::space::{Layer, Space};
use kernel::schema::tuning::{
    BAND_HALF, BAND_POW, DUST_FULL, LAYER_SCAN_MAX, LAYER_SCAN_MIN, LEVEL_POW, PHASE0, STORM_ON,
    WIND_X, WIND_Y,
};
use serde::Deserialize;

use crate::mech::{Config, Error};

// 强度曲线幂次、尘带形幂次 / 半幅、尘满档、平静门限、层号探测上下界、风向两分量、初相位：
//
// 口径不变：强度曲线为正弦半周 + 幂次（禁改面，对照 `worldsim/weather.py:79-86`）；层号探测
// 上下界源于 `kernel::engine::space::Space` 无层枚举读口（见模块头注「层枚举缺口」）；风向
// 取固定东向、初相位恒零（本 crate 的天气不持抽序面）。

/// 四邻偏移（`x` 轴 ±1、`y` 轴 ±1；上下层邻接另算）。
const NEIGHBOR_OFFSETS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// 五档文案闭集（逐字保留；对照 `worldsim/weather.py:89` 的 `_TIER_NAMES`）。
const TIER_NAMES: [&str; 5] = ["无风", "浮尘", "扬沙", "沙尘暴", "强沙尘暴"];

/// 一层的底尘快照（列序 `y * w + x`）。
#[derive(Clone, Debug, PartialEq)]
struct Base {
    /// 网格宽。
    w: i32,
    /// 底尘列。
    cells: Vec<u8>,
}

/// 天气参数与演化状态（11 个冻结键 + 私有状态）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weather {
    /// 天气开关（`[weather].enabled`）。
    pub enabled: bool,
    /// 强度周期（`[weather].period`）。
    pub period: f64,
    /// 尘带移速（`[weather].speed`）。
    pub speed: f64,
    /// 强度峰值（`[weather].peak`）。
    pub peak: f64,
    /// 室内因子（`[weather].indoor_factor`）。
    pub indoor_factor: f64,
    /// 剂量率（`[weather].dose_rate`）。
    pub dose_rate: f64,
    /// 剂量衰减（`[weather].dose_decay`）。
    pub dose_decay: f64,
    /// 尘带宽度（`[weather].band_w`）。
    pub band_w: f64,
    /// 四界（五档判据；`[weather].tier_bounds`，四值）。
    pub tier_bounds: [f64; 4],
    /// 画布上限（`[weather].canvas_cap`）。
    pub canvas_cap: usize,
    /// 强制锁态（`[weather].forced_level`）。
    pub forced_level: Option<f64>,

    /// 构造期采样的底尘快照（层号 → 底尘）。
    #[serde(skip)]
    base: BTreeMap<i32, Base>,
    /// 构造期采样的室内掩膜（层号 → 掩膜列，列序同底尘）。
    #[serde(skip)]
    indoor: BTreeMap<i32, Vec<bool>>,
    /// 当前尘面（层号 → 尘列）。
    #[serde(skip)]
    dust: BTreeMap<i32, Vec<u8>>,
    /// 世界相位偏移（构造参数）：同一配置下不同世界种子给出不同相位初值，
    /// 天气序列因此随世界而异（2026-12-15 裁决；`PHASE0` 常量仍是机制基点）。
    /// 不进档：它是世界种子的纯函数派生量，恢复面按同种子同路径重算即一致。
    #[serde(skip)]
    phase0: f64,
    /// 当前强度。
    #[serde(skip)]
    level: f64,
    /// 当前回合号。
    #[serde(skip)]
    round_no: u64,
}

/// 一回合的天况（`tick` 的返回体；`specs/world_mech.md:161`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Sky {
    /// 尘强（`level`）。
    pub level: f64,
    /// 档位（1..=5，与五档文案同序）。
    pub tier: u8,
    /// 五档文案（逐字：`无风` / `浮尘` / `扬沙` / `沙尘暴` / `强沙尘暴`）。
    pub text: String,
    /// 回合号。
    pub round: u64,
}

impl Weather {
    /// 直接从配置段 `crate::mech::config::Weather` 构造（免除 JSON 往返）。
    pub fn from_config(
        space: &Space,
        params: &crate::mech::config::Weather,
        phase0: f64,
    ) -> Result<Weather, Error> {
        let canvas_cap = usize::try_from(params.canvas_cap).map_err(|_| Error::Config {
            origin: PathBuf::from("worldsim.yaml"),
            line: 0,
            why: Config::OutOfRange {
                key: "weather.canvas_cap",
            },
        })?;
        Self::new(
            space,
            Weather {
                enabled: params.enabled,
                period: params.period,
                speed: params.speed,
                peak: params.peak,
                indoor_factor: params.indoor_factor,
                dose_rate: params.dose_rate,
                dose_decay: params.dose_decay,
                band_w: params.band_w,
                tier_bounds: params.tier_bounds,
                canvas_cap,
                forced_level: params.forced_level,
                base: BTreeMap::new(),
                indoor: BTreeMap::new(),
                dust: BTreeMap::new(),
                phase0: 0.0,
                level: 0.0,
                round_no: 0,
            },
            phase0,
        )
    }

    /// 构造期闸：四界严格递增，否则构造期 `Err`。
    ///
    /// `phase0` 是世界相位偏移（弧度，调用方从世界种子派生）：只平移强度/尘带
    /// 相位，不改机制形状；不在配置键面内（十一键冻结不受触碰）。
    pub fn new(space: &Space, params: Weather, phase0: f64) -> Result<Weather, Error> {
        let Weather {
            enabled,
            period,
            speed,
            peak,
            indoor_factor,
            dose_rate,
            dose_decay,
            band_w,
            tier_bounds,
            canvas_cap,
            forced_level,
            ..
        } = params;
        if !tier_bounds.array_windows::<2>().all(|w| w[0] < w[1]) {
            return Err(Error::Config {
                origin: PathBuf::from("worldsim.yaml"),
                line: 0,
                why: Config::OutOfRange {
                    key: "weather.tier_bounds",
                },
            });
        }
        let mut base = BTreeMap::new();
        let mut indoor = BTreeMap::new();
        for z in layer_zs(space) {
            let Some(layer) = space.layer_of(z) else {
                continue;
            };
            let (w, _) = layer.size();
            let cells = layer.dust().to_vec();
            base.insert(
                z,
                Base {
                    w,
                    cells: cells.clone(),
                },
            );
            indoor.insert(z, indoor_mask(space, z));
        }
        let dust = base.iter().map(|(z, b)| (*z, b.cells.clone())).collect();
        Ok(Weather {
            enabled,
            period,
            speed,
            peak,
            indoor_factor,
            dose_rate,
            dose_decay,
            band_w,
            tier_bounds,
            canvas_cap,
            forced_level,
            base,
            indoor,
            dust,
            phase0,
            level: 0.0,
            round_no: 0,
        })
    }

    /// 推进一回合：重算尘强、演化各层尘面，返回当回合天况。
    ///
    /// **`enabled` 门控**（冻结节 `[weather].enabled`）：关断时尘强恒 0（档位 1「无风」、
    /// 各层只保底尘），与参照实现 `worldsim/weather.py:193` 同式
    /// （`lvl = self.level_at(round_no) if self.params.enabled else _ZERO`）；`forced_level`
    /// 不得越过该门控。
    pub fn tick(&mut self, round_no: u64) -> Sky {
        let level = if self.enabled {
            self.level_at(round_no)
        } else {
            0.0
        };
        self.level = level;
        self.round_no = round_no;
        let over_cap = self.over_cap();
        let mut dust = BTreeMap::new();
        for (z, base) in &self.base {
            let cells = if *z >= 0 && level > STORM_ON && !over_cap {
                self.storm_layer(*z, base, round_no, level)
            } else {
                base.cells.clone()
            };
            dust.insert(*z, cells);
        }
        self.dust = dust;
        let tier = tier_of(level, &self.tier_bounds);
        Sky {
            level,
            tier: u8::try_from(tier + 1).unwrap_or(1),
            text: tier_text(tier),
            round: round_no,
        }
    }

    /// 当前尘强（`tick` 后可读）。
    pub fn level(&self) -> f64 {
        self.level
    }

    /// 当前五档天况文案（基于当前尘强派生）。
    pub fn text(&self) -> String {
        tier_text(tier_of(self.level, &self.tier_bounds))
    }

    /// 当前回合号（`tick` 后可读）。
    pub fn round_no(&self) -> u64 {
        self.round_no
    }

    /// 当前尘面（层号 → 尘列）。
    pub fn dust(&self) -> &BTreeMap<i32, Vec<u8>> {
        &self.dust
    }

    /// 强度曲线（正弦半周 + 幂次，禁改面；`forced_level` 强制锁态恒等覆盖）。
    ///
    /// 对照参照实现 `worldsim/weather.py:184-189` 的 `level_at`。
    fn level_at(&self, round_no: u64) -> f64 {
        if let Some(forced) = self.forced_level {
            return forced;
        }
        if self.period <= 0.0 {
            return 0.0;
        }
        let phase = TAU * round_f64(round_no) / self.period + PHASE0 + self.phase0;
        self.peak * phase.sin().max(0.0).powf(LEVEL_POW)
    }

    /// 层格数合计是否超出画布上限（超出 ⇒ 只保底尘；对照 `worldsim/weather.py:195-200`）。
    fn over_cap(&self) -> bool {
        let total = self
            .base
            .values()
            .fold(0usize, |acc, b| acc.saturating_add(b.cells.len()));
        total > self.canvas_cap
    }

    /// 尘带演化：沿风向的带形按强度抬升尘面，室内格乘室内因子。
    ///
    /// 对照参照实现 `worldsim/weather.py:212-225` 的 `_storm_layer`。
    fn storm_layer(&self, z: i32, base: &Base, round_no: u64, level: f64) -> Vec<u8> {
        let mut out = base.cells.clone();
        if self.band_w <= 0.0 {
            return out;
        }
        let Some(indoor) = self.indoor.get(&z) else {
            return out;
        };
        let w = usize::try_from(base.w).unwrap_or(0);
        if w == 0 {
            return out;
        }
        let speed_r = self.speed * round_f64(round_no);
        for (k, cell) in out.iter_mut().enumerate() {
            let x = i32::try_from(k % w).unwrap_or(0);
            let y = i32::try_from(k / w).unwrap_or(0);
            let u = f64::from(x) * WIND_X + f64::from(y) * WIND_Y;
            let band = BAND_HALF
                + BAND_HALF * (((u - speed_r) / self.band_w * TAU) + PHASE0 + self.phase0).cos();
            let mut add = (DUST_FULL - f64::from(*cell)) * level * band.powf(BAND_POW);
            if indoor.get(k).copied().unwrap_or(false) {
                add *= self.indoor_factor;
            }
            let v = (f64::from(*cell) + add).clamp(0.0, DUST_FULL);
            *cell = byte(v);
        }
        out
    }
}

/// 空间里存在的层号（升序）。
///
/// `kernel::engine::space::Space` 当前只给 `layer_of(z)` 逐层取，没有层枚举读口
/// （见模块头注「层枚举缺口」），故按 [`LAYER_SCAN_MIN`]..=[`LAYER_SCAN_MAX`] 探测。
pub fn layer_zs(space: &Space) -> Vec<i32> {
    (LAYER_SCAN_MIN..=LAYER_SCAN_MAX)
        .filter(|z| space.layer_of(*z).is_some())
        .collect()
}

/// 室内掩膜（层号 → 室内列，列序 `y * w + x`）。
pub fn indoor_cells(space: &Space) -> BTreeMap<u8, Vec<bool>> {
    let mut out = BTreeMap::new();
    for z in layer_zs(space) {
        let Ok(key) = u8::try_from(z) else {
            continue;
        };
        out.insert(key, indoor_mask(space, z));
    }
    out
}

/// 一层的室内掩膜（该层内不可从地图边界连通到达的格 = 室内）。
///
/// 参照实现的室内面来自 `place_areas` ∪ `footprint`（`worldsim/sight.py:74-86`），
/// 而 `kernel::engine::space` 的这两面私有且无公开读口，故按边界连通性派生
/// （语义「真室外必须与边界连通」同参照实现 `worldsim/sight.py:89-119`）。
pub fn indoor_mask(space: &Space, z: i32) -> Vec<bool> {
    let Some(layer) = space.layer_of(z) else {
        return Vec::new();
    };
    let (w, h) = layer.size();
    let wu = usize::try_from(w).unwrap_or(0);
    let hu = usize::try_from(h).unwrap_or(0);
    let mut outdoor = vec![false; wu.saturating_mul(hu)];
    let mut queue: VecDeque<(i32, i32)> = VecDeque::new();
    for x in 0..w {
        seed_outdoor(layer, x, 0, &mut outdoor, &mut queue);
        seed_outdoor(layer, x, h - 1, &mut outdoor, &mut queue);
    }
    for y in 0..h {
        seed_outdoor(layer, 0, y, &mut outdoor, &mut queue);
        seed_outdoor(layer, w - 1, y, &mut outdoor, &mut queue);
    }
    while let Some((x, y)) = queue.pop_front() {
        for (dx, dy) in NEIGHBOR_OFFSETS {
            let (nx, ny) = (x + dx, y + dy);
            if !layer.in_bounds(nx, ny) {
                continue;
            }
            let Some(idx) = layer.index(nx, ny) else {
                continue;
            };
            if outdoor[idx] || layer.blocked_at(nx, ny).unwrap_or(false) {
                continue;
            }
            outdoor[idx] = true;
            queue.push_back((nx, ny));
        }
    }
    outdoor.iter().map(|is_out| !*is_out).collect()
}

/// 边界种子：该格在界内、未被阻光且尚未入室外集时入队。
fn seed_outdoor(
    layer: &Layer,
    x: i32,
    y: i32,
    outdoor: &mut [bool],
    queue: &mut VecDeque<(i32, i32)>,
) {
    let Some(idx) = layer.index(x, y) else {
        return;
    };
    if outdoor[idx] || layer.blocked_at(x, y).unwrap_or(false) {
        return;
    }
    outdoor[idx] = true;
    queue.push_back((x, y));
}

/// 五档档位（0 起的下标；相邻界判定用 `array_windows`）。
///
/// 判据逐字抄 `04-世界推演.md:528-535`：`< tier_bounds[0]` ⇒ 0；
/// `tier_bounds[0] ≤ level < tier_bounds[1]` ⇒ 1；……；`level ≥ tier_bounds[3]` ⇒ 4。
fn tier_of(level: f64, bounds: &[f64; 4]) -> usize {
    let mut tier = 0usize;
    for (i, w) in bounds.array_windows::<2>().enumerate() {
        let (lo, hi) = (w[0], w[1]);
        if level >= hi {
            tier = i + 2;
        } else if level >= lo {
            tier = i + 1;
            break;
        } else {
            break;
        }
    }
    tier
}

/// 五档文案（逐字；`tier` 为 0 起的档位下标）。
fn tier_text(tier: usize) -> String {
    TIER_NAMES
        .get(tier)
        .copied()
        .unwrap_or(TIER_NAMES[0])
        .to_string()
}

/// 回合号转 `f64`（不用 `as` 截断；超 `u32` 范围饱和）。
/// `f64` → `u8` 的截断（调用处已把值 clamp 到 `[0, DUST_FULL]`）。
#[expect(
    clippy::cast_possible_truncation,
    reason = "值域已 clamp 到 [0, 255]，落在 u8 域内"
)]
fn byte(value: f64) -> u8 {
    value.trunc() as u8
}

fn round_f64(round_no: u64) -> f64 {
    f64::from(u32::try_from(round_no).unwrap_or(u32::MAX))
}
