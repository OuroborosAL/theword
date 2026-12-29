//! 光场与视线：传播核、目击者判定（L3「空间/光/天气」子层）。
//!
//! 口径说明（实现期裁决，均有出处）：

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

use kernel::engine::space::{Cell, Kind, Layer, Space};
use kernel::schema::consts::DARK_LIGHT;
use kernel::schema::tuning::{DUST_BLOCK, DUST_FULL, SIGHT_DUST_DAMP, SIGHT_RANGE};
use serde::Deserialize;

use crate::mech::weather::{indoor_cells as weather_indoor_cells, indoor_mask, layer_zs};
use crate::mech::{Config, Error};

// 视线最大步数、站尘压视距系数、尘墙阈值（`sight.yaml` 的 `sight_range` /
// `sight_dust_damp` / `dust_block` 三个冻结键值）：定义点已迁入 `kernel::schema::tuning`
//
// 待定口径：规格的 `witnesses_of` 逐字签名不含 `Params`
// （`specs/world_mech.md:242-208`），故三只与 `sight.yaml` 同值（校准仍以 `sight.yaml`
// 为单源，见模块头注）。

/// `f64` → `usize` 的截断（步数，值域非负）。
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "步数非负且远小于 usize 域"
)]
fn steps(value: f64) -> usize {
    value.trunc() as usize
}

/// 四邻偏移（`x` 轴 ±1、`y` 轴 ±1；上下层邻接另算）。
const NEIGHBOR_OFFSETS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// 名称别名（kernel_engine 规格 §1.7 D7 裁决：`Name` 是本模块侧的名称别名）。
pub type Name = String;

/// 观察者 newtype：靠类型区分主体客体，不靠参数顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Observer(
    /// 观察者所在格。
    pub Cell,
);

/// 目标 newtype：靠类型区分主体客体，不靠参数顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Subject(
    /// 目标所在格。
    pub Cell,
);

impl Observer {
    /// 观察者所在格。
    pub fn cell(self) -> Cell {
        self.0
    }
}

impl Subject {
    /// 目标所在格。
    pub fn cell(self) -> Cell {
        self.0
    }
}

/// 目击者集合（具名结构，不用 `(Vec<Name>, Vec<Name>)` 元组）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Witnesses {
    /// 观察者：不在事发现场格、但按判据序能看见事发现场格的占用者名（看见 = 细节）。
    pub observers: Vec<Name>,
    /// 目标：占用者格就在事发现场格、且该现场被至少一名观察者看见的占用者名。
    pub subjects: Vec<Name>,
}

/// 视线参数（`sight` 段 10 键；**不进配置快照**）。
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Params {
    /// 每格基础衰减（`light_decay`）。
    pub light_decay: f64,
    /// 衰减下限（`light_min`）。
    pub light_min: f64,
    /// 每格尘的吃光系数（`fog_k`）。
    pub fog_k: f64,
    /// 浓到这份上等于一堵尘墙（`dust_block`）。
    pub dust_block: u16,
    /// 室外格天光缺省值（`daylight_default`）。
    pub daylight_default: f64,
    /// 夜阈（`dark_light`）：与 `kernel::schema::consts::DARK_LIGHT` 同值的配置侧键；
    /// 判定实际取该常量单源，本字段不参与判定。
    pub dark_light: f64,
    /// 视线最大步数（`sight_range`）。
    pub sight_range: u32,
    /// 听觉半径（`hear_radius`）：本模块的目击者面只判「看见」，听觉面归调用方。
    pub hear_radius: f64,
    /// 跨一层楼在听觉距离上折算的额外格数（`floor_weight`）。
    pub floor_weight: f64,
    /// 站尘压视距系数（`sight_dust_damp`）。
    pub sight_dust_damp: f64,
}

/// 一层的光（列序 `y * w + x`）。
#[derive(Clone, Debug, PartialEq)]
struct Light {
    /// 网格宽。
    w: i32,
    /// 网格高。
    h: i32,
    /// 亮度列。
    values: Vec<f64>,
}

/// 光场值（逐层亮度面；`specs/world_mech.md:197`）。
///
/// 天光是环境项（只落在室外格、不参与传播），逐格传播的是光源
/// （对照参照实现 `worldsim/sight.py:176-214`）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    /// 逐层亮度（层号 → 层光）。
    layers: BTreeMap<i32, Light>,
}

/// 掩膜缓存：室内掩膜按层缓存，**失效只认 `space.rev`**。
#[derive(Clone, Debug, Default)]
pub struct Cache {
    /// 建立缓存时的空间修订号（`space.revision()`）。
    rev: u32,
    /// 逐层室内掩膜（层号 → 掩膜列）。
    entries: BTreeMap<i32, Vec<bool>>,
    /// 缓存命中计数（失效后归零）。
    hits: u32,
}

impl Cache {
    /// 新建空掩膜缓存（绑定单一空间实例用）。
    pub fn new() -> Self {
        Self::default()
    }

    /// 缓存命中计数（`space.invalidate` 之后归零）。
    pub fn hits(&self) -> u32 {
        self.hits
    }

    /// 在既有缓存上算光场（掩膜缓存按 `space.rev` 失效）。
    ///
    /// 掩膜的定义点仍是 `crate::mech::weather::indoor_mask`（单副本）；本方法只负责按层
    /// 缓存它，失效判据只认 `space.revision()`。
    ///
    /// `daylight` 为 `None` 表示环境天光未知：室外格不起天光（亮度 0），不回落到
    /// [`Params::daylight_default`]。要按配置缺省白天计算时，调用方传入
    /// `Some(params.daylight_default)`。
    pub fn light_field(&mut self, space: &Space, params: &Params, daylight: Option<f64>) -> Field {
        let rev = space.revision();
        if self.rev != rev {
            self.rev = rev;
            self.entries.clear();
            self.hits = 0;
        }
        let daylight = daylight.unwrap_or(0.0);
        let mut layers = BTreeMap::new();
        for z in layer_zs(space) {
            let Some(layer) = space.layer_of(z) else {
                continue;
            };
            let (w, h) = layer.size();
            let n = usize::try_from(w)
                .unwrap_or(0)
                .saturating_mul(usize::try_from(h).unwrap_or(0));
            let cached = self.entries.get(&z).cloned();
            let indoor = match cached {
                Some(mask) => {
                    self.hits = self.hits.saturating_add(1);
                    mask
                }
                None => {
                    let fresh = indoor_mask(space, z);
                    self.entries.insert(z, fresh.clone());
                    fresh
                }
            };
            let mut values = vec![0.0f64; n];
            for (idx, is_indoor) in indoor.iter().enumerate() {
                if *is_indoor {
                    continue;
                }
                if let Some(slot) = values.get_mut(idx) {
                    *slot = daylight;
                }
            }
            propagate(space, params, z, layer, &mut values);
            layers.insert(z, Light { w, h, values });
        }
        Field { layers }
    }
}

/// 光场（无缓存版；掩膜每次现算，语义与 [`Cache::light_field`] 相同）。
///
/// `daylight` 为 `None` 时室外不起天光，不代入 `daylight_default`。
pub fn light_field(space: &Space, params: &Params, daylight: Option<f64>) -> Field {
    Cache::new().light_field(space, params, daylight)
}

/// 取某格亮度（无层 / 该层无天光项 / 越界都算暗）。
pub fn light_at(light: &Field, cell: &Cell) -> f64 {
    let Cell(z, x, y) = *cell;
    let Some(layer) = light.layers.get(&z) else {
        return 0.0;
    };
    if x < 0 || y < 0 || x >= layer.w || y >= layer.h {
        return 0.0;
    }
    let Ok(ux) = usize::try_from(x) else {
        return 0.0;
    };
    let Ok(uy) = usize::try_from(y) else {
        return 0.0;
    };
    let Ok(w) = usize::try_from(layer.w) else {
        return 0.0;
    };
    let Some(value) = layer.values.get(uy * w + ux) else {
        return 0.0;
    };
    *value
}

/// 室内掩膜（同源代理：定义点在 `crate::mech::weather::indoor_cells`，本模块不写第二份实现）。
pub fn indoor_cells(space: &Space) -> BTreeMap<u8, Vec<bool>> {
    weather_indoor_cells(space)
}

/// 可见场（泛洪预筛）：从 `from` 出发不穿阻光格与浓尘墙可达的格集。
pub fn sight_field(space: &Space, from: &Cell) -> BTreeSet<Cell> {
    let mut seen = BTreeSet::new();
    let Cell(z0, x0, y0) = *from;
    let Some(layer0) = space.layer_of(z0) else {
        return seen;
    };
    if !layer0.in_bounds(x0, y0) {
        return seen;
    }
    seen.insert(*from);
    let Some(idx0) = layer0.index(x0, y0) else {
        return seen;
    };
    let dust0 = f64::from(layer0.dust().get(idx0).copied().unwrap_or(0)) / DUST_FULL;
    let range_f =
        f64::from(u32::try_from(SIGHT_RANGE).unwrap_or(u32::MAX)) * (1.0 - SIGHT_DUST_DAMP * dust0);
    let range = steps(range_f).max(1);
    let mut queue: VecDeque<(Cell, usize)> = VecDeque::new();
    queue.push_back((*from, 0));
    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= range {
            continue;
        }
        let Cell(z, x, y) = cur;
        let Some(layer) = space.layer_of(z) else {
            continue;
        };
        for (dx, dy) in NEIGHBOR_OFFSETS {
            let (nx, ny) = (x + dx, y + dy);
            if !layer.in_bounds(nx, ny) {
                continue;
            }
            let next = Cell(z, nx, ny);
            if seen.contains(&next) {
                continue;
            }
            let Some(nidx) = layer.index(nx, ny) else {
                continue;
            };
            let blocked = layer.blocked_at(nx, ny).unwrap_or(false);
            let dust = layer.dust().get(nidx).copied().unwrap_or(0);
            if blocked || dust >= DUST_BLOCK {
                seen.insert(next);
                continue;
            }
            seen.insert(next);
            queue.push_back((next, depth + 1));
        }
        if layer.open_at(x, y).unwrap_or(false) {
            for dz in [1i32, -1] {
                let nz = z + dz;
                if space.layer_of(nz).is_none() {
                    continue;
                }
                let next = Cell(nz, x, y);
                if seen.insert(next) {
                    queue.push_back((next, depth + 1));
                }
            }
        }
    }
    seen
}

/// 几何可见 + 明暗判定（判据序不可换：同格 → 泛洪预筛 → 直线可达 → 携光 → 亮度）。
///
/// `light` 为 `None` 时不判明暗（视作有光）；`lamps` 里的格自带光源（提灯者自曝）。
pub fn can_see(
    space: &Space,
    light: Option<&Field>,
    lamps: Option<&BTreeSet<Cell>>,
    observer: Observer,
    subject: Subject,
) -> bool {
    let (obs, tgt) = (observer.cell(), subject.cell());
    if obs == tgt {
        return true;
    }
    if !sight_field(space, &obs).contains(&tgt) {
        return false;
    }
    if !has_los(space, &obs, &tgt) {
        return false;
    }
    if let Some(lamps) = lamps
        && lamps.contains(&tgt)
    {
        return true;
    }
    let Some(light) = light else {
        return true;
    };
    light_at(light, &tgt) >= DARK_LIGHT
}

/// 某格发生的事：谁看得见（观察者）、谁被看见（目标）。
pub fn witnesses_of(
    space: &Space,
    at: &Cell,
    occupants: &BTreeMap<Name, Cell>,
    light: Option<&Field>,
    lamps: Option<&BTreeSet<Cell>>,
) -> Result<Witnesses, Error> {
    if space.layer_of(at.0).is_none() {
        return Err(Error::Config {
            origin: PathBuf::from("space.json"),
            line: 0,
            why: Config::MissingKey { key: "sight.at" },
        });
    }
    let mut observers = Vec::new();
    for (name, cell) in occupants {
        if cell == at {
            continue;
        }
        if can_see(space, light, lamps, Observer(*cell), Subject(*at)) {
            observers.push(name.clone());
        }
    }
    let mut subjects = Vec::new();
    if !observers.is_empty() {
        for (name, cell) in occupants {
            if cell == at {
                subjects.push(name.clone());
            }
        }
    }
    Ok(Witnesses {
        observers,
        subjects,
    })
}

/// 逐格传播光源（阻光格上的光源不发光；尘吃光；浓尘成墙）。
///
/// 对照参照实现 `worldsim/sight.py:192-212`。
fn propagate(space: &Space, params: &Params, z: i32, layer: &Layer, values: &mut [f64]) {
    let mut queue: VecDeque<(i32, i32, f64)> = VecDeque::new();
    for (cell, intensity, _role) in space.sources() {
        seed_light(layer, values, &mut queue, *cell, z, *intensity);
    }
    for obj in space.objects() {
        if obj.kind() != Kind::Lamp || !obj.lit() || obj.carried_by().is_none() {
            continue;
        }
        seed_light(layer, values, &mut queue, obj.cell(), z, obj.intensity());
    }
    while let Some((x, y, lum)) = queue.pop_front() {
        let Some(idx) = layer.index(x, y) else {
            continue;
        };
        let dust = f64::from(layer.dust().get(idx).copied().unwrap_or(0)) / DUST_FULL;
        let next_lum = lum * (params.light_decay - params.fog_k * dust).max(params.light_min);
        if dust >= f64::from(params.dust_block) / DUST_FULL || next_lum < params.light_min {
            continue;
        }
        for (dx, dy) in NEIGHBOR_OFFSETS {
            let (nx, ny) = (x + dx, y + dy);
            if !layer.in_bounds(nx, ny) {
                continue;
            }
            let Some(nidx) = layer.index(nx, ny) else {
                continue;
            };
            if layer.blocked_at(nx, ny).unwrap_or(false) {
                continue;
            }
            if next_lum > values.get(nidx).copied().unwrap_or(0.0) {
                if let Some(slot) = values.get_mut(nidx) {
                    *slot = next_lum;
                }
                queue.push_back((nx, ny, next_lum));
            }
        }
    }
}

/// 光源入队（阻光格上的光源不发光）。
fn seed_light(
    layer: &Layer,
    values: &mut [f64],
    queue: &mut VecDeque<(i32, i32, f64)>,
    cell: Cell,
    z: i32,
    intensity: f64,
) {
    let Cell(sz, x, y) = cell;
    if sz != z {
        return;
    }
    if !layer.in_bounds(x, y) {
        return;
    }
    let Some(idx) = layer.index(x, y) else {
        return;
    };
    if layer.blocked_at(x, y).unwrap_or(false) {
        return;
    }
    if intensity > values.get(idx).copied().unwrap_or(0.0)
        && let Some(slot) = values.get_mut(idx)
    {
        *slot = intensity;
    }
    queue.push_back((x, y, intensity));
}

/// 两格间有无直线视线（含跨层：跨层两头都得看得见楼梯井那一格）。
///
/// 对照参照实现 `worldsim/sight.py:266-284` 的 `has_los`。
fn has_los(space: &Space, a: &Cell, b: &Cell) -> bool {
    if a == b {
        return true;
    }
    let (az, ax, ay) = (a.0, a.1, a.2);
    let (bz, bx, by) = (b.0, b.1, b.2);
    let Some(layer_a) = space.layer_of(az) else {
        return false;
    };
    if az == bz {
        return los2d(layer_a, (ax, ay), (bx, by));
    }
    let Some(layer_b) = space.layer_of(bz) else {
        return false;
    };
    for (sx, sy) in shafts(space, az, bz) {
        if los2d(layer_a, (ax, ay), (sx, sy)) && los2d(layer_b, (sx, sy), (bx, by)) {
            return true;
        }
    }
    false
}

/// 同层两点直线视线（超覆盖 DDA：擦角也算挡住）。
///
/// 对照参照实现 `worldsim/sight.py:227-252` 的 `_los2d`。
fn los2d(layer: &Layer, from: (i32, i32), to: (i32, i32)) -> bool {
    let (x0, y0) = from;
    let (x1, y1) = to;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let nx = dx.abs();
    let ny = dy.abs();
    if nx == 0 && ny == 0 {
        return true;
    }
    let sx = if dx > 0 {
        1
    } else if dx < 0 {
        -1
    } else {
        0
    };
    let sy = if dy > 0 {
        1
    } else if dy < 0 {
        -1
    } else {
        0
    };
    let inf = f64::INFINITY;
    let mut tmx = if nx == 0 { inf } else { 0.5 / f64::from(nx) };
    let mut tmy = if ny == 0 { inf } else { 0.5 / f64::from(ny) };
    let tdx = if nx == 0 { inf } else { 1.0 / f64::from(nx) };
    let tdy = if ny == 0 { inf } else { 1.0 / f64::from(ny) };
    let mut cx = x0;
    let mut cy = y0;
    for _ in 0..(nx + ny + 2) {
        if tmx <= tmy {
            cx += sx;
            tmx += tdx;
        } else {
            cy += sy;
            tmy += tdy;
        }
        if (cx, cy) == (x1, y1) {
            return true;
        }
        if !layer.in_bounds(cx, cy) {
            return false;
        }
        let Some(idx) = layer.index(cx, cy) else {
            return false;
        };
        if layer.blocked_at(cx, cy).unwrap_or(false) {
            return false;
        }
        if layer.dust().get(idx).copied().unwrap_or(0) >= DUST_BLOCK {
            return false;
        }
    }
    false
}

/// 两层之间的楼梯井格（区间内每层都标开口的同一格）。
///
/// 对照参照实现 `worldsim/sight.py:255-264` 的 `shafts`。
fn shafts(space: &Space, z0: i32, z1: i32) -> Vec<(i32, i32)> {
    let (lo, hi) = (z0.min(z1), z0.max(z1));
    if lo == hi {
        return Vec::new();
    }
    let mut inter: Option<BTreeSet<(i32, i32)>> = None;
    for z in lo..=hi {
        let Some(layer) = space.layer_of(z) else {
            return Vec::new();
        };
        let w = usize::try_from(layer.size().0).unwrap_or(1).max(1);
        let mut set = BTreeSet::new();
        for (idx, is_open) in layer.open().iter().enumerate() {
            if !*is_open {
                continue;
            }
            let x = i32::try_from(idx % w).unwrap_or(0);
            let y = i32::try_from(idx / w).unwrap_or(0);
            set.insert((x, y));
        }
        inter = Some(match inter {
            None => set,
            Some(prev) => prev.intersection(&set).copied().collect(),
        });
    }
    inter
        .map(|set| set.into_iter().collect())
        .unwrap_or_default()
}
