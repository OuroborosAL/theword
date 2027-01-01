//! 分层几何 + BFS 连通分量与最短路（纯几何、零 IO）。
//!
//! 口径说明（实现期裁决，均有出处）：

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;

use crate::schema::tuning::VERSION;
use serde::de::{Deserializer, Error as DeError};
use serde::{Deserialize, Serialize, Serializer};

/// 四邻偏移（`x` 轴 ±1、`y` 轴 ±1）；上下层同格另算（跨层只走脚下 `open` 的格）。
///
/// 常量数组按项迭代，零手写下标（`04-世界推演.md:391`）。
const NEIGHBOR_OFFSETS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// 上下层偏移（`z` 轴 ±1）。
const LEVEL_OFFSETS: [i32; 2] = [1, -1];

/// 档面 `producer` 字面（参照实现为 `worldsim.space`，本 crate 用自己的路径）。
const PRODUCER: &str = "kernel_engine.space";

/// 宽松解码的中间形：数字判别值或词面。
///
/// 地形 / 结构两闭集的判别值是冻结数字（`Terrain` 0/1/2、`Form` 0/4/5/7），
/// 角色 / 物件种类的档面词面是小写词（`Role`、`Kind`）；解码期两者都收，
/// 序列化一律写规格给的正面形式。
#[derive(Deserialize)]
#[serde(untagged)]
enum Wire {
    /// 数字判别值。
    Num(u64),
    /// 词面。
    Word(String),
}

/// 按词面反查闭集变体（词面表是闭集自带的唯一一份）。
fn word_of<T: Copy>(word: &str, candidates: &[T], of: fn(T) -> &'static str) -> Option<T> {
    candidates.iter().copied().find(|c| of(*c) == word)
}

/// 格坐标恒为三元组 `(z, x, y)`（参照 `worldsim/space.py:10`；D7 裁决：定义点落本模块）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Cell(pub i32, pub i32, pub i32);

/// 地形闭集：值序冻结（`worldsim/space.py:18`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Terrain {
    /// 可站地面。
    Ground = 0,
    /// 阻光地形：不可通行。
    SightBlock = 1,
    /// 水：不可通行。
    Water = 2,
}

impl Terrain {
    /// 冻结判别值（值序不可改，`worldsim/space.py:18`）。
    fn code(self) -> u8 {
        match self {
            Terrain::Ground => 0,
            Terrain::SightBlock => 1,
            Terrain::Water => 2,
        }
    }

    /// 词面（宽容解码用）。
    fn word(self) -> &'static str {
        match self {
            Terrain::Ground => "ground",
            Terrain::SightBlock => "sight_block",
            Terrain::Water => "water",
        }
    }
}

impl Serialize for Terrain {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.code())
    }
}

impl<'de> Deserialize<'de> for Terrain {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        const WORDS: &[&str] = &["ground", "sight_block", "water"];
        match Wire::deserialize(deserializer)? {
            Wire::Num(0) => Ok(Terrain::Ground),
            Wire::Num(1) => Ok(Terrain::SightBlock),
            Wire::Num(2) => Ok(Terrain::Water),
            Wire::Num(other) => Err(DeError::custom(format!(
                "地形判别值只收 0 / 1 / 2，得 {other}"
            ))),
            Wire::Word(word) => match word_of(
                &word,
                &[Terrain::Ground, Terrain::SightBlock, Terrain::Water],
                Terrain::word,
            ) {
                Some(found) => Ok(found),
                None => Err(DeError::unknown_variant(&word, WORDS)),
            },
        }
    }
}

/// 结构闭集：值序冻结；判别值 3 与 6 是保留空位，不复用、不重排（`04-世界推演.md:382`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Form {
    /// 无结构。
    None = 0,
    /// 墙（判别值 4）。
    Wall = 4,
    /// 门（判别值 5）。
    Door = 5,
    /// 窗（判别值 7）。
    Window = 7,
}

impl Form {
    /// 冻结判别值（3 与 6 是保留空位，不复用、不重排）。
    fn code(self) -> u8 {
        match self {
            Form::None => 0,
            Form::Wall => 4,
            Form::Door => 5,
            Form::Window => 7,
        }
    }

    /// 词面（宽容解码用）。
    fn word(self) -> &'static str {
        match self {
            Form::None => "none",
            Form::Wall => "wall",
            Form::Door => "door",
            Form::Window => "window",
        }
    }
}

impl Serialize for Form {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.code())
    }
}

impl<'de> Deserialize<'de> for Form {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        const WORDS: &[&str] = &["none", "wall", "door", "window"];
        match Wire::deserialize(deserializer)? {
            Wire::Num(0) => Ok(Form::None),
            Wire::Num(4) => Ok(Form::Wall),
            Wire::Num(5) => Ok(Form::Door),
            Wire::Num(7) => Ok(Form::Window),
            Wire::Num(other) => Err(DeError::custom(format!(
                "结构判别值只收 0 / 4 / 5 / 7（3 与 6 是保留空位），得 {other}"
            ))),
            Wire::Word(word) => match word_of(
                &word,
                &[Form::None, Form::Wall, Form::Door, Form::Window],
                Form::word,
            ) {
                Some(found) => Ok(found),
                None => Err(DeError::unknown_variant(&word, WORDS)),
            },
        }
    }
}

/// 光源角色闭集：`lamp` 禁入（灯唯一由物件表派生，`04-世界推演.md:383`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// 窗光。
    Window,
    /// 门光。
    Door,
    /// 竖井光。
    Shaft,
}

impl Role {
    /// 档面词面（闭集词面表，与解码同源）。
    fn word(self) -> &'static str {
        match self {
            Role::Window => "window",
            Role::Door => "door",
            Role::Shaft => "shaft",
        }
    }
}

impl Serialize for Role {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.word())
    }
}

impl<'de> Deserialize<'de> for Role {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        const WORDS: &[&str] = &["window", "door", "shaft"];
        match Wire::deserialize(deserializer)? {
            Wire::Num(0) => Ok(Role::Window),
            Wire::Num(1) => Ok(Role::Door),
            Wire::Num(2) => Ok(Role::Shaft),
            Wire::Num(other) => Err(DeError::custom(format!(
                "光源角色只收 0 / 1 / 2（lamp 禁入），得 {other}"
            ))),
            Wire::Word(word) => {
                match word_of(&word, &[Role::Window, Role::Door, Role::Shaft], Role::word) {
                    Some(found) => Ok(found),
                    None => Err(DeError::unknown_variant(&word, WORDS)),
                }
            }
        }
    }
}

/// 物件种类闭集（`04-世界推演.md:385`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// 门。
    Door,
    /// 灯（唯一由物件表派生的光源）。
    Lamp,
    /// 道具。
    Prop,
    /// 尸体。
    Corpse,
}

impl Kind {
    /// 档面词面（闭集词面表，与解码同源）。
    fn word(self) -> &'static str {
        match self {
            Kind::Door => "door",
            Kind::Lamp => "lamp",
            Kind::Prop => "prop",
            Kind::Corpse => "corpse",
        }
    }
}

impl Serialize for Kind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.word())
    }
}

impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        const WORDS: &[&str] = &["door", "lamp", "prop", "corpse"];
        match Wire::deserialize(deserializer)? {
            Wire::Num(0) => Ok(Kind::Door),
            Wire::Num(1) => Ok(Kind::Lamp),
            Wire::Num(2) => Ok(Kind::Prop),
            Wire::Num(3) => Ok(Kind::Corpse),
            Wire::Num(other) => Err(DeError::custom(format!(
                "物件种类判别值只收 0 / 1 / 2 / 3，得 {other}"
            ))),
            Wire::Word(word) => match word_of(
                &word,
                &[Kind::Door, Kind::Lamp, Kind::Prop, Kind::Corpse],
                Kind::word,
            ) {
                Some(found) => Ok(found),
                None => Err(DeError::unknown_variant(&word, WORDS)),
            },
        }
    }
}

/// 一层网格反序列化校验用线形结构（与 [`Layer`] 逐字段同形，并校验维度与列长）。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayerWire {
    z: i32,
    w: i32,
    h: i32,
    terrain: Vec<Terrain>,
    blocked: Vec<bool>,
    #[serde(rename = "struct")]
    r#struct: Vec<Form>,
    open: Vec<bool>,
    dust: Vec<u8>,
}

impl TryFrom<LayerWire> for Layer {
    type Error = String;

    fn try_from(raw: LayerWire) -> Result<Self, Self::Error> {
        let (Ok(w), Ok(h)) = (usize::try_from(raw.w), usize::try_from(raw.h)) else {
            return Err(format!("层尺寸不可为负：w={}, h={}", raw.w, raw.h));
        };
        let Some(expected) = w.checked_mul(h) else {
            return Err(format!("层尺寸溢出：w={}, h={}", raw.w, raw.h));
        };
        if raw.terrain.len() != expected
            || raw.blocked.len() != expected
            || raw.r#struct.len() != expected
            || raw.open.len() != expected
            || raw.dust.len() != expected
        {
            return Err(format!(
                "层列长与 w*h={expected} 不一致（terrain={}, blocked={}, struct={}, open={}, dust={}）",
                raw.terrain.len(),
                raw.blocked.len(),
                raw.r#struct.len(),
                raw.open.len(),
                raw.dust.len()
            ));
        }
        Ok(Layer {
            z: raw.z,
            w: raw.w,
            h: raw.h,
            terrain: raw.terrain,
            blocked: raw.blocked,
            r#struct: raw.r#struct,
            open: raw.open,
            dust: raw.dust,
        })
    }
}

/// 一层网格：八键档面，字段私有。
///
/// 键面：`z` / `w` / `h` / `terrain` / `blocked` / `struct` / `open` / `dust`（`04-世界推演.md:425`）。
/// 列下标式为 `y * w + x`（`worldsim/space.py:67`）。
///
/// `struct` 列的值域是结构闭集 [`Form`]（判别值 `0/4/5/7`，`04-世界推演.md:382`），
/// 与物件种类闭集 [`Kind`] 不是同一个域；缺省整列填 `Form::None`（参照 `worldsim/space.py:63`
/// 的 `STRUCT_NONE = 0`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "LayerWire")]
pub struct Layer {
    /// 层号。
    z: i32,
    /// 网格宽。
    w: i32,
    /// 网格高。
    h: i32,
    /// 地形列。
    terrain: Vec<Terrain>,
    /// 阻光 / 关门列。
    blocked: Vec<bool>,
    /// 结构列（结构闭集 [`Form`]，落数字判别值）。
    #[serde(rename = "struct")]
    r#struct: Vec<Form>,
    /// 跨层开口列。
    open: Vec<bool>,
    /// 尘列（0-255）。
    dust: Vec<u8>,
}

impl Layer {
    /// 造一层全 `Ground` 的网格（列长与 `w * h` 一致）。
    ///
    /// 结构列缺省 `Form::None`（参照实现 `worldsim/space.py:63` 的 `STRUCT_NONE = 0`）。
    fn new(z: i32, w: i32, h: i32) -> Self {
        let n = grid_len(w, h);
        Layer {
            z,
            w,
            h,
            terrain: vec![Terrain::Ground; n],
            blocked: vec![false; n],
            r#struct: vec![Form::None; n],
            open: vec![false; n],
            dust: vec![0u8; n],
        }
    }

    /// 层号（`z`）。
    pub fn z(&self) -> i32 {
        self.z
    }

    /// 网格尺寸 `(w, h)`。
    pub fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    /// 格坐标是否在界内。
    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && x < self.w && y >= 0 && y < self.h
    }

    /// 格坐标到列下标的换算（`y * w + x`）；越界返回 `None`。
    pub fn index(&self, x: i32, y: i32) -> Option<usize> {
        if !self.in_bounds(x, y) {
            return None;
        }
        let w = usize::try_from(self.w).ok()?;
        let ux = usize::try_from(x).ok()?;
        let uy = usize::try_from(y).ok()?;
        Some(uy * w + ux)
    }

    /// 地形列只读切片。
    pub fn terrain(&self) -> &[Terrain] {
        &self.terrain
    }

    /// 地形列可写切片（直改几何后须调 [`Space::invalidate`]）。
    pub fn terrain_mut(&mut self) -> &mut [Terrain] {
        &mut self.terrain
    }

    /// 阻光 / 关门列只读切片。
    pub fn blocked(&self) -> &[bool] {
        &self.blocked
    }

    /// 阻光 / 关门列可写切片（直改几何后须调 [`Space::invalidate`]）。
    pub fn blocked_mut(&mut self) -> &mut [bool] {
        &mut self.blocked
    }

    /// 结构列只读切片（值域为结构闭集 [`Form`]）。
    pub fn structs(&self) -> &[Form] {
        &self.r#struct
    }

    /// 结构列可写切片（直改几何后须调 [`Space::invalidate`]）。
    pub fn structs_mut(&mut self) -> &mut [Form] {
        &mut self.r#struct
    }

    /// 跨层开口列只读切片（跨层邻接只走脚下 `open` 的格）。
    pub fn open(&self) -> &[bool] {
        &self.open
    }

    /// 跨层开口列可写切片（直改几何后须调 [`Space::invalidate`]）。
    pub fn open_mut(&mut self) -> &mut [bool] {
        &mut self.open
    }

    /// 尘列只读切片（0-255）。
    pub fn dust(&self) -> &[u8] {
        &self.dust
    }

    /// 尘列可写切片。
    pub fn dust_mut(&mut self) -> &mut [u8] {
        &mut self.dust
    }

    /// 单格地形（越界返回 `None`）。
    pub fn terrain_at(&self, x: i32, y: i32) -> Option<Terrain> {
        let idx = self.index(x, y)?;
        self.terrain.get(idx).copied()
    }

    /// 单格是否阻光 / 关门（越界返回 `None`）。
    pub fn blocked_at(&self, x: i32, y: i32) -> Option<bool> {
        let idx = self.index(x, y)?;
        self.blocked.get(idx).copied()
    }

    /// 单格是否是跨层开口（越界返回 `None`）。
    pub fn open_at(&self, x: i32, y: i32) -> Option<bool> {
        let idx = self.index(x, y)?;
        self.open.get(idx).copied()
    }
}

/// 一件东西：九键档面，字段私有。
///
/// 键面：`id` / `kind` / `name` / `cell` / `closed` / `lit` / `carried_by` / `hidden` / `intensity`
/// （`04-世界推演.md:380`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Object {
    /// 物件标识。
    id: String,
    /// 物件种类。
    kind: Kind,
    /// 显示名。
    name: String,
    /// 所在格。
    cell: Cell,
    /// 是否关门（门类物件）。
    closed: bool,
    /// 是否点亮（灯类物件）。
    lit: bool,
    /// 携带者（`None` = 未被携带）。
    carried_by: Option<String>,
    /// 是否隐藏。
    hidden: bool,
    /// 光强。
    intensity: f64,
}

impl Object {
    /// 构造一件物件（缺省非关门、未点亮、未被携带、非隐藏、光强 0.0）。
    #[must_use]
    pub fn new(id: impl Into<String>, kind: Kind, name: impl Into<String>, cell: Cell) -> Self {
        Self {
            id: id.into(),
            kind,
            name: name.into(),
            cell,
            closed: false,
            lit: false,
            carried_by: None,
            hidden: false,
            intensity: 0.0,
        }
    }

    /// 设置关门状态（链式构造辅助）。
    #[must_use]
    pub fn with_closed(mut self, closed: bool) -> Self {
        self.closed = closed;
        self
    }

    /// 设置点亮状态（链式构造辅助）。
    #[must_use]
    pub fn with_lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    /// 设置携带者（链式构造辅助）。
    #[must_use]
    pub fn with_carried_by(mut self, carrier: Option<String>) -> Self {
        self.carried_by = carrier;
        self
    }

    /// 设置隐藏状态（链式构造辅助）。
    #[must_use]
    pub fn with_hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }

    /// 设置光强（链式构造辅助）。
    #[must_use]
    pub fn with_intensity(mut self, intensity: f64) -> Self {
        self.intensity = intensity;
        self
    }

    /// 物件标识。
    pub fn id(&self) -> &str {
        &self.id
    }

    /// 物件种类。
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// 显示名。
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 所在格。
    pub fn cell(&self) -> Cell {
        self.cell
    }

    /// 是否关门。
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// 是否点亮。
    pub fn lit(&self) -> bool {
        self.lit
    }

    /// 携带者（`None` = 未被携带；灯被拿起即退出地面光源）。
    pub fn carried_by(&self) -> Option<&str> {
        self.carried_by.as_deref()
    }

    /// 是否隐藏。
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// 光强。
    pub fn intensity(&self) -> f64 {
        self.intensity
    }
}

/// 空间动态变更错误面。
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum MutationError {
    /// 物件标识重复。
    #[error("object id already exists: {id}")]
    DuplicateId {
        /// 重复的物件标识。
        id: String,
    },
    /// 物件或光源不存在。
    #[error("object or source not found: {id}")]
    NotFound {
        /// 缺失的标识或下标说明。
        id: String,
    },
    /// 格坐标越界或所属层不存在。
    #[error("cell out of bounds: {cell:?}")]
    OutOfBounds {
        /// 越界的格坐标。
        cell: Cell,
    },
    /// 光强非法（非有限或为负）。
    #[error("invalid intensity: {value}")]
    InvalidIntensity {
        /// 非法光强值。
        value: f64,
    },
    /// 名称或标识为空。
    #[error("name or id must not be empty")]
    EmptyName,
}

/// 路径预算断。
///
/// 预算断是可判别错误，不是静默 `None`：调用方必须能分辨「不连通」（`Ok(None)`）
/// 与「预算断」（`Err(Exceeded::Budget { .. })`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Exceeded {
    /// 路径长度超出预算。
    #[error("path budget exceeded: max_len = {max_len}")]
    Budget {
        /// 允许的最大步数（边数）。
        max_len: usize,
    },
}

/// 连通分量缓存（不入档；`worldsim/space.py:120` 「缓存四件不入档」）。
#[derive(Clone, Debug, Default)]
struct Cache {
    /// 建立缓存时的 `rev`；与 `Space::rev` 不一致即失效。
    rev: u32,
    /// 连通分量号表；`None` = 尚未计算。
    comp: Option<Arc<HashMap<Cell, u32>>>,
}

/// 空间反序列化校验用线形结构（校验 `version == VERSION` 及维度非负）。
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpaceWire {
    version: u32,
    producer: String,
    w: i32,
    h: i32,
    origin: (i32, i32),
    layers: BTreeMap<i32, Layer>,
    place_cells: BTreeMap<String, Cell>,
    place_areas: BTreeMap<String, Vec<Cell>>,
    sources: Vec<(Cell, f64, Role)>,
    objects: Vec<Object>,
    rev: u32,
    city: BTreeMap<String, serde_json::Value>,
    entrance: BTreeMap<String, Cell>,
    groups: BTreeMap<String, Vec<Cell>>,
    footprint: BTreeMap<String, (i32, i32, i32, i32)>,
}

impl TryFrom<SpaceWire> for Space {
    type Error = String;

    fn try_from(raw: SpaceWire) -> Result<Self, Self::Error> {
        if raw.version != VERSION {
            return Err(format!(
                "空间档面版本不符：期望 {VERSION}，得 {}",
                raw.version
            ));
        }
        if raw.w < 0 || raw.h < 0 {
            return Err(format!("空间尺寸不可为负：w={}, h={}", raw.w, raw.h));
        }
        Ok(Space {
            version: raw.version,
            producer: raw.producer,
            w: raw.w,
            h: raw.h,
            origin: raw.origin,
            layers: raw.layers,
            place_cells: raw.place_cells,
            place_areas: raw.place_areas,
            sources: raw.sources,
            objects: raw.objects,
            rev: raw.rev,
            city: raw.city,
            entrance: raw.entrance,
            groups: raw.groups,
            footprint: raw.footprint,
            cache: RefCell::new(Cache::default()),
        })
    }
}

/// 分层空间：十五键档面，字段私有。
///
/// 键面：`version` / `producer` / `w` / `h` / `origin` / `layers` / `place_cells` /
/// `place_areas` / `sources` / `objects` / `rev` / `city` / `entrance` / `groups` /
/// `footprint`（`04-世界推演.md:378`）。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "SpaceWire")]
pub struct Space {
    /// 档面版本。
    version: u32,
    /// 档面产出者。
    producer: String,
    /// 网格宽。
    w: i32,
    /// 网格高。
    h: i32,
    /// 原点偏移。
    origin: (i32, i32),
    /// 分层网格（按 `z` 升序）。
    layers: BTreeMap<i32, Layer>,
    /// 地点代表格。
    place_cells: BTreeMap<String, Cell>,
    /// 地点区域格集。
    place_areas: BTreeMap<String, Vec<Cell>>,
    /// 持久光源（`lamp` 禁入）。
    sources: Vec<(Cell, f64, Role)>,
    /// 物件表。
    objects: Vec<Object>,
    /// 修订号（`invalidate` 自增）。
    rev: u32,
    /// 城市自由映射。
    city: BTreeMap<String, serde_json::Value>,
    /// 入口格。
    entrance: BTreeMap<String, Cell>,
    /// 地点层级。
    groups: BTreeMap<String, Vec<Cell>>,
    /// 地点包围盒 `(x0, y0, x1, y1)`。
    footprint: BTreeMap<String, (i32, i32, i32, i32)>,
    /// 连通分量缓存（不入档）。
    #[serde(skip)]
    cache: RefCell<Cache>,
}

impl PartialEq for Space {
    /// 只比较十五键档面；缓存不入比较（缓存是派生量）。
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
            && self.producer == other.producer
            && self.w == other.w
            && self.h == other.h
            && self.origin == other.origin
            && self.layers == other.layers
            && self.place_cells == other.place_cells
            && self.place_areas == other.place_areas
            && self.sources == other.sources
            && self.objects == other.objects
            && self.rev == other.rev
            && self.city == other.city
            && self.entrance == other.entrance
            && self.groups == other.groups
            && self.footprint == other.footprint
    }
}

impl Space {
    /// 构造：`w` / `h` 为网格尺寸，`origin` 为原点偏移。
    ///
    /// 新空间无层；用 [`Space::layer`] 取（必要时创建）一层网格。
    pub fn new(w: i32, h: i32, origin: (i32, i32)) -> Self {
        Space {
            version: VERSION,
            producer: PRODUCER.to_string(),
            w,
            h,
            origin,
            layers: BTreeMap::new(),
            place_cells: BTreeMap::new(),
            place_areas: BTreeMap::new(),
            sources: Vec::new(),
            objects: Vec::new(),
            rev: 0,
            city: BTreeMap::new(),
            entrance: BTreeMap::new(),
            groups: BTreeMap::new(),
            footprint: BTreeMap::new(),
            cache: RefCell::new(Cache::default()),
        }
    }

    /// 取（必要时创建）一层网格；新建层为全 `Ground`。
    pub fn layer(&mut self, z: i32) -> &mut Layer {
        let (w, h) = (self.w, self.h);
        self.layers
            .entry(z)
            .or_insert_with(move || Layer::new(z, w, h))
    }

    /// 直改几何后调用：清缓存并自增 `rev`（下游 `sight` 侧以 `rev` 变化判失效）。
    pub fn invalidate(&mut self) {
        self.rev = self.rev.saturating_add(1);
        let mut cache = self.cache.borrow_mut();
        cache.rev = self.rev;
        cache.comp = None;
    }

    /// 可通行判定：阻光地形 / 水 / 关门格 / 越界格一律不可通行。
    pub fn passable(&self, cell: &Cell) -> bool {
        let Cell(z, x, y) = *cell;
        let Some(layer) = self.layers.get(&z) else {
            return false;
        };
        let Some(idx) = layer.index(x, y) else {
            return false;
        };
        if layer.blocked.get(idx).copied().unwrap_or(false) {
            return false;
        }
        match layer.terrain.get(idx).copied() {
            Some(Terrain::Water) | Some(Terrain::SightBlock) | None => false,
            Some(Terrain::Ground) => true,
        }
    }

    /// 连通分量号；不可站或层不存在 ⇒ `None`。
    ///
    /// 分量号按层序、行序扫描顺序分配（`worldsim/space.py:277-295`）：隔水 / 隔墙 ⇒ 分量号不同。
    /// 结果以 `rev` 为键缓存，`invalidate` 后必重算。
    pub fn reach(&self, cell: &Cell) -> Option<u32> {
        let comp = self.components();
        comp.get(cell).copied()
    }

    /// 最短路：不可连通 ⇒ `Ok(None)`；超长度预算 ⇒ `Err(Exceeded::Budget { .. })`。
    ///
    /// 返回的路径含起点与终点；`max_len` 是允许的最大步数（边数）。
    /// 邻接展开为四邻 + 上下层同格，且跨层只走「脚下 `open`」的格（`worldsim/space.py:268-275`）。
    pub fn path(
        &self,
        from: &Cell,
        to: &Cell,
        max_len: usize,
    ) -> Result<Option<Vec<Cell>>, Exceeded> {
        if from == to {
            return Ok(Some(Vec::new()));
        }
        if !self.passable(from) || !self.passable(to) {
            return Ok(None);
        }
        let comp = self.components();
        let (Some(ca), Some(cb)) = (comp.get(from).copied(), comp.get(to).copied()) else {
            return Ok(None);
        };
        if ca != cb {
            return Ok(None);
        }
        self.search_bounded(from, to, max_len)
    }

    /// 网格尺寸。
    pub fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    /// 某层的只读视图。
    pub fn layer_of(&self, z: i32) -> Option<&Layer> {
        self.layers.get(&z)
    }

    /// 物件表只读切片（画面层与 `sight` 取灯用）。
    pub fn objects(&self) -> &[Object] {
        &self.objects
    }

    /// 按标识查找物件（只读）。
    #[must_use]
    pub fn get_object(&self, id: &str) -> Option<&Object> {
        self.objects.iter().find(|obj| obj.id == id)
    }

    /// 持久光源只读切片（`lamp` 禁入）。
    pub fn sources(&self) -> &[(Cell, f64, Role)] {
        &self.sources
    }

    /// 地点代表格（只读）。
    #[must_use]
    pub fn place_cell(&self, name: &str) -> Option<Cell> {
        self.place_cells.get(name).copied()
    }

    /// 全部地点代表格（只读）。
    #[must_use]
    pub fn place_cells(&self) -> &BTreeMap<String, Cell> {
        &self.place_cells
    }

    /// 格坐标是否落在已有层的界内。
    fn cell_in_bounds(&self, cell: &Cell) -> bool {
        self.layers
            .get(&cell.0)
            .is_some_and(|layer| layer.in_bounds(cell.1, cell.2))
    }

    /// 校验光强非负且有限。
    fn check_intensity(intensity: f64) -> Result<(), MutationError> {
        if !intensity.is_finite() || intensity < 0.0 {
            return Err(MutationError::InvalidIntensity { value: intensity });
        }
        Ok(())
    }

    /// 新增物件（校验非空/重 ID/边界/光强，成功后自动 `invalidate`）。
    pub fn add_object(&mut self, obj: Object) -> Result<(), MutationError> {
        if obj.id.trim().is_empty() {
            return Err(MutationError::EmptyName);
        }
        if self.objects.iter().any(|existing| existing.id == obj.id) {
            return Err(MutationError::DuplicateId { id: obj.id });
        }
        if !self.cell_in_bounds(&obj.cell) {
            return Err(MutationError::OutOfBounds { cell: obj.cell });
        }
        Self::check_intensity(obj.intensity)?;
        self.objects.push(obj);
        self.invalidate();
        Ok(())
    }

    /// 移动物件到指定格（校验存在与边界，成功后自动 `invalidate`）。
    pub fn move_object(&mut self, id: &str, cell: Cell) -> Result<(), MutationError> {
        if !self.cell_in_bounds(&cell) {
            return Err(MutationError::OutOfBounds { cell });
        }
        let Some(obj) = self.objects.iter_mut().find(|existing| existing.id == id) else {
            return Err(MutationError::NotFound { id: id.to_string() });
        };
        obj.cell = cell;
        self.invalidate();
        Ok(())
    }

    /// 移除物件并返回被移除实例（成功后自动 `invalidate`）。
    pub fn remove_object(&mut self, id: &str) -> Result<Object, MutationError> {
        let Some(idx) = self.objects.iter().position(|existing| existing.id == id) else {
            return Err(MutationError::NotFound { id: id.to_string() });
        };
        let removed = self.objects.remove(idx);
        self.invalidate();
        Ok(removed)
    }

    /// 设置物件开关状态（`open = true` 表示打开即 `closed = false`）。
    ///
    /// 若物件为 `Kind::Door`，同步更新所在格 `blocked` 列（门关阻通行/视线，门开放行），并自动 `invalidate`。
    pub fn set_object_open(&mut self, id: &str, open: bool) -> Result<(), MutationError> {
        let Some(obj) = self.objects.iter_mut().find(|existing| existing.id == id) else {
            return Err(MutationError::NotFound { id: id.to_string() });
        };
        obj.closed = !open;
        let is_door = obj.kind == Kind::Door;
        let cell = obj.cell;
        if is_door
            && let Some(layer) = self.layers.get_mut(&cell.0)
            && let Some(idx) = layer.index(cell.1, cell.2)
            && let Some(slot) = layer.blocked.get_mut(idx)
        {
            *slot = !open;
        }
        self.invalidate();
        Ok(())
    }

    /// 设置物件点亮状态（如灯具开关），成功后自动 `invalidate`。
    pub fn set_object_lit(&mut self, id: &str, lit: bool) -> Result<(), MutationError> {
        let Some(obj) = self.objects.iter_mut().find(|existing| existing.id == id) else {
            return Err(MutationError::NotFound { id: id.to_string() });
        };
        obj.lit = lit;
        self.invalidate();
        Ok(())
    }

    /// 设置物件携带者（`None` 表示放下），成功后自动 `invalidate`。
    pub fn set_object_carried_by(
        &mut self,
        id: &str,
        carrier: Option<String>,
    ) -> Result<(), MutationError> {
        let Some(obj) = self.objects.iter_mut().find(|existing| existing.id == id) else {
            return Err(MutationError::NotFound { id: id.to_string() });
        };
        obj.carried_by = carrier;
        self.invalidate();
        Ok(())
    }

    /// 设置物件隐藏状态，成功后自动 `invalidate`。
    pub fn set_object_hidden(&mut self, id: &str, hidden: bool) -> Result<(), MutationError> {
        let Some(obj) = self.objects.iter_mut().find(|existing| existing.id == id) else {
            return Err(MutationError::NotFound { id: id.to_string() });
        };
        obj.hidden = hidden;
        self.invalidate();
        Ok(())
    }

    /// 设置物件光强（校验非负有限），成功后自动 `invalidate`。
    pub fn set_object_intensity(&mut self, id: &str, intensity: f64) -> Result<(), MutationError> {
        Self::check_intensity(intensity)?;
        let Some(obj) = self.objects.iter_mut().find(|existing| existing.id == id) else {
            return Err(MutationError::NotFound { id: id.to_string() });
        };
        obj.intensity = intensity;
        self.invalidate();
        Ok(())
    }

    /// 新增持久光源（校验边界与光强，返回下标），成功后自动 `invalidate`。
    ///
    /// 注：线形契约 `sources: Vec<(Cell, f64, Role)>` 无 `id` / `lit` 字段；
    /// 开关持久光源请用 [`Space::set_source_intensity`]（设 `0.0` 即熄灭），灯具开关请用 [`Space::set_object_lit`]。
    pub fn add_source(
        &mut self,
        cell: Cell,
        intensity: f64,
        role: Role,
    ) -> Result<usize, MutationError> {
        if !self.cell_in_bounds(&cell) {
            return Err(MutationError::OutOfBounds { cell });
        }
        Self::check_intensity(intensity)?;
        let idx = self.sources.len();
        self.sources.push((cell, intensity, role));
        self.invalidate();
        Ok(idx)
    }

    /// 更新指定下标持久光源的光强（校验非负有限，设 `0.0` 即熄灭），成功后自动 `invalidate`。
    pub fn set_source_intensity(
        &mut self,
        idx: usize,
        intensity: f64,
    ) -> Result<(), MutationError> {
        Self::check_intensity(intensity)?;
        let Some(entry) = self.sources.get_mut(idx) else {
            return Err(MutationError::NotFound {
                id: format!("source[{idx}]"),
            });
        };
        entry.1 = intensity;
        self.invalidate();
        Ok(())
    }

    /// 移除指定下标持久光源，成功后自动 `invalidate`。
    pub fn remove_source(&mut self, idx: usize) -> Result<(Cell, f64, Role), MutationError> {
        if idx >= self.sources.len() {
            return Err(MutationError::NotFound {
                id: format!("source[{idx}]"),
            });
        }
        let removed = self.sources.remove(idx);
        self.invalidate();
        Ok(removed)
    }

    /// 设置或更新地点代表格（校验非空名称与边界），成功后自动 `invalidate`。
    pub fn set_place_cell(&mut self, name: &str, cell: Cell) -> Result<(), MutationError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(MutationError::EmptyName);
        }
        if !self.cell_in_bounds(&cell) {
            return Err(MutationError::OutOfBounds { cell });
        }
        self.place_cells.insert(trimmed.to_string(), cell);
        self.invalidate();
        Ok(())
    }

    /// 修订号（`invalidate` 自增）。
    pub fn revision(&self) -> u32 {
        self.rev
    }

    /// 连通分量表（以 `rev` 为键缓存）。
    fn components(&self) -> Arc<HashMap<Cell, u32>> {
        {
            let cache = self.cache.borrow();
            if cache.rev == self.rev
                && let Some(comp) = &cache.comp
            {
                return Arc::clone(comp);
            }
        }
        let fresh = Arc::new(self.scan_components());
        let mut cache = self.cache.borrow_mut();
        cache.rev = self.rev;
        cache.comp = Some(Arc::clone(&fresh));
        fresh
    }

    /// 扫描全空间求连通分量（层序、行序扫描，编号自 1 起）。
    fn scan_components(&self) -> HashMap<Cell, u32> {
        let mut comp: HashMap<Cell, u32> = HashMap::new();
        let mut cur: u32 = 0;
        for (z, layer) in &self.layers {
            for y in 0..layer.h {
                for x in 0..layer.w {
                    let p = Cell(*z, x, y);
                    if comp.contains_key(&p) || !self.passable(&p) {
                        continue;
                    }
                    cur += 1;
                    comp.insert(p, cur);
                    let mut queue: VecDeque<Cell> = VecDeque::new();
                    queue.push_back(p);
                    while let Some(k) = queue.pop_front() {
                        let (neighbors, count) = self.step_cells(&k);
                        for nb in neighbors.into_iter().take(count) {
                            if comp.contains_key(&nb) || !self.passable(&nb) {
                                continue;
                            }
                            comp.insert(nb, cur);
                            queue.push_back(nb);
                        }
                    }
                }
            }
        }
        comp
    }

    /// 一步可达的邻格（栈上 `[Cell; 6]`，零堆分配）：同层四邻 + 上下层同格（跨层只走脚下 `open` 的格）。
    fn step_cells(&self, cell: &Cell) -> ([Cell; 6], usize) {
        let Cell(z, x, y) = *cell;
        let mut out = [*cell; 6];
        let mut len = 0usize;
        let Some(layer) = self.layers.get(&z) else {
            return (out, 0);
        };
        for (dx, dy) in NEIGHBOR_OFFSETS {
            let (nx, ny) = (x + dx, y + dy);
            if layer.in_bounds(nx, ny)
                && let Some(slot) = out.get_mut(len)
            {
                *slot = Cell(z, nx, ny);
                len += 1;
            }
        }
        if layer.open_at(x, y).unwrap_or(false) {
            for dz in LEVEL_OFFSETS {
                let nz = z + dz;
                if self.layers.contains_key(&nz)
                    && let Some(slot) = out.get_mut(len)
                {
                    *slot = Cell(nz, x, y);
                    len += 1;
                }
            }
        }
        (out, len)
    }

    /// 受深度预算限制的 BFS 最短路（一旦扩展深度超过 `max_len` 立即返回 `Exceeded::Budget`）。
    fn search_bounded(
        &self,
        from: &Cell,
        to: &Cell,
        max_len: usize,
    ) -> Result<Option<Vec<Cell>>, Exceeded> {
        let mut prev: HashMap<Cell, Cell> = HashMap::new();
        let mut queue: VecDeque<(Cell, usize)> = VecDeque::new();
        prev.insert(*from, *from);
        queue.push_back((*from, 0));
        while let Some((cur, depth)) = queue.pop_front() {
            let (neighbors, count) = self.step_cells(&cur);
            for nb in neighbors.into_iter().take(count) {
                if prev.contains_key(&nb) || !self.passable(&nb) {
                    continue;
                }
                let next_depth = depth + 1;
                if next_depth > max_len {
                    return Err(Exceeded::Budget { max_len });
                }
                prev.insert(nb, cur);
                if &nb == to {
                    return Ok(Some(rebuild(&prev, from, to)));
                }
                queue.push_back((nb, next_depth));
            }
        }
        Ok(None)
    }
}

/// 网格列数（`w * h`；负数或溢出按 0 处理）。
fn grid_len(w: i32, h: i32) -> usize {
    let (Ok(w), Ok(h)) = (usize::try_from(w), usize::try_from(h)) else {
        return 0;
    };
    w.saturating_mul(h)
}

/// 沿 `prev` 回溯重建路径（含起点与终点）。
fn rebuild(prev: &HashMap<Cell, Cell>, from: &Cell, to: &Cell) -> Vec<Cell> {
    let mut out: Vec<Cell> = Vec::new();
    let mut cur = *to;
    loop {
        out.push(cur);
        if cur == *from {
            break;
        }
        let Some(parent) = prev.get(&cur).copied() else {
            break;
        };
        cur = parent;
    }
    out.reverse();
    out
}
