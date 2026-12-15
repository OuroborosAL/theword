//! 数值可调项单源（总纲 §4.0「数值可调项单源」条；`02-crate与目标文件.md:17`）。
//!
//! 本文件是全仓**裸数值可调项**的唯一合法定义点：任何
//! `const NAME: 数值类型 = 数字字面量` 只能落在这里，业务模块只 `use`，不得就地定义、
//! 不得在自家模块「页面」里自行调整。
//!
//! 判据：`py -3.15 tools/check_tuning.py rewrite` 退出码 0（该脚本豁免本文件）。
//!
//! 本文件只放 `const`；不放类型、不放函数。

// 变更本文件时同步改：迁移映射清单（`refactor-spec-v2` 侧登记）与各业务模块的 `use`。

// ============================================================================
// ============================================================================

/// 契约版本：全仓唯一定义点（总纲 §12.6 判据 `rg -n 'pub const SCHEMA_VERSION'` 定义点恰一处）。
pub const SCHEMA_VERSION: i64 = 1;

/// 日长与倒退闸：两者都由日长派生，日长口径若改（时辰制、日界）只改这一处。
pub const HOURS_PER_DAY: f64 = 24.0;

/// 夜阈（明暗阈值）：`kernel_engine::daylight` 与 `world_mech::sight` 共用同一 const（值 0.12）。
///
/// 与天光三档分档阈（`DESCRIBE_DARK` / `DESCRIBE_DIM`）是**不同组**，互不派生。
pub const DARK_LIGHT: f64 = 0.12;

/// tmp 名撞车时的重试上限（`create_new` 撞到既有 tmp 就换 ns 重来）。
pub const TMP_RETRY: u32 = 8;

/// （原文件此处无文档注释；语义见原定义处 `crates/kernel_schema/src/model.rs:576`。）
pub const EPS: f64 = 1e-9;

/// 账本明细尾部上限（L1 单一定义点；总纲 §11.2.13）。
pub const LEDGER_TAIL_CAP: usize = 5000;

/// 降级 ctx 的字符上限（总纲 §3.2.3 约束 3）。
///
/// 数值总纲未固定（规格附表 #5）；本件按旧树 `_MAX_CTX_CHARS` 取 5000，锁定后不改。
/// 画面层 `text_render_plugin` 复用同一常量，不另定上限。
pub const MAX_CTX: usize = 5000;

/// 规范 JSON 的浮点值域闸下界：非零浮点的绝对值小于它即拒收。
pub const KERNEL_SCHEMA_VALUE_EPS: f64 = 1e-4;

// ============================================================================
// ============================================================================

/// 一拍的时长（小时）。`Clock::advance` 的 `None` 分支用它；缺省即「一整拍 = 一回合」。
pub const HOURS_PER_ROUND: f64 = 3.0;

/// 正午天光基准（公式形禁改，参照 `worldsim/timeenv.py`）。
pub const NOON_LIGHT: f64 = 0.78;

/// 夜半天光。
pub const NIGHT_LIGHT: f64 = 0.045;

/// 拂晓 / 黄昏天光。
pub const DAWN_LIGHT: f64 = 0.22;

/// 文案分档：全黑阈（与 `DARK_LIGHT` 不同组，04-世界推演.md:554）。
pub const DESCRIBE_DARK: f64 = 0.08;

/// 文案分档：昏昧阈。
pub const DESCRIBE_DIM: f64 = 0.30;

/// 一时辰小时数。
pub const SHICHEN_HOURS: f64 = 2.0;

/// 钟初时（`Clock::new` 的缺省起点，供装配面取用）。
pub const DEFAULT_HOUR: f64 = 8.0;

// `RNG_STATE_INTS`（原值 625）**不在本件**：它是 `N + 1` 这种**公式派生值**（状态面整数
// 不放派生式」豁免、留在消费模块。
// 定义点与旧路径再导出：`kernel_engine::rng`（`pub use` 保持 `kernel_engine::rng::RNG_STATE_INTS`
// 引用路径不变）。本文件只放基准值 [`N`]。

/// 状态字个数（状态数组的维）。
pub const N: usize = 624;

/// 回火的混合参数 `M`。
pub const M: usize = 397;

/// 派生版本号。改动会改变所有既有种子下的随机序列。
pub const RNG_DERIVE_VERSION: u32 = 1;

/// 判定链步数：四步（`Classify` / `Cause` / `Consequences` / `Agency`）。
///
/// 与 `world_mech::judge::Step::ALL.len()` 相等，由 world_mech 侧断言钉住
/// （Step 在 L3，L2 不得引用，见 04-世界推演.md:499）。
pub const KERNEL_ENGINE_JUDGE_STEPS: usize = 4;

/// 档面 `version` 字面（新建空间写 1）。
pub const VERSION: u32 = 1;

// ============================================================================
// ============================================================================

/// 内存原子上限（默认口径）：200_000。
///
/// 归档阈值由它派生（比率 3/4 具名），改上限不必记得同步改阈值。
pub const MAX_ATOMS_IN_MEMORY: usize = 200_000;

/// 建册时的首代代际号。
pub const FIRST_GENERATION: i64 = 1;

/// 归档阈值的比率分子（内存上限 × 3/4）。
pub const KERNEL_STORE_ATOM_ARCHIVE_NUM: usize = 3;

/// 归档阈值的比率分母（分子见 [`KERNEL_STORE_ATOM_ARCHIVE_NUM`]）。
pub const KERNEL_STORE_ATOM_ARCHIVE_DEN: usize = 4;

// ============================================================================
// ============================================================================

/// 批次容器的预分配上限（条）。
///
/// 批次数上界是条目数，但条目多时一次性按条目数预分配会白占内存；取一个固定上限做
/// 预分配起点，不足时由 `Vec` 自行增长（`Vec::with_capacity` 只影响首次分配的容量，
/// 不影响正确性）。
pub const PREALLOC_CAP: usize = 64;

/// 客户端缺省端口（§6.6 / §6.2：`client` 的关键类型之一）。
pub const DEFAULT_PORT: u16 = 8080;

/// 缺省重试次数（§6.10：`retries` 缺省 2）。
pub const DEFAULT_RETRIES: u8 = 2;

/// 撞帽判据的分子：产出 token 数达到 `max_new` 的九成即视为撞上输出预算帽。
pub const NEAR_CAP_NUM: u32 = 9;

/// 撞帽判据的分母（与 `NEAR_CAP_NUM` 合成 `max_new * 0.9`）。
pub const NEAR_CAP_DEN: u32 = 10;

/// 超时缺省档的秒数下界（§6.6 派生一：`max(600, max_new * 1.2)` 秒）。
pub const TIMEOUT_FLOOR_S: u64 = 600;

/// 重试退避基数（毫秒）：两次尝试之间的**最小**等待。
pub const BACKOFF_BASE_MS: u64 = 200;

/// 重试抖动上界（毫秒）：实际等待 = 退避 + 抖动，抖动取 `[0, BACKOFF_JITTER_MS]`。
pub const BACKOFF_JITTER_MS: u64 = 120;

/// 重试退避倍增的档位上限（`2^6`）：再高的档没有实际意义，且避免位移溢出。
pub const BACKOFF_MAX_SHIFT: u32 = 6;

/// 复读尾窗长度（字）。**值来自参照实现 `decon/rep.py:24`**（`REP_WINDOW = 48`）。
pub const REP_WINDOW: usize = 48;

/// 计数预筛阈（×3）。**值来自参照实现 `decon/rep.py:25`**（`REP_MIN_COUNT = 3`）。
pub const REP_MIN_COUNT: usize = 3;

/// 检查后推进步长（字）。**值来自参照实现 `decon/rep.py:26`**（`REP_STEP = 512`）。
pub const REP_STEP: usize = 512;

/// 缺省首检点（字）。**值来自参照实现 `decon/rep.py:27`**（`REP_FIRST_DEFAULT = 1500`）。
pub const REP_FIRST_DEFAULT: usize = 1500;

/// （原文件此处无文档注释；语义见原定义处 `crates/llm_client/src/transport.rs:928`。）
pub const HEAD: usize = 200;

/// 生成超时派生因子的分子（`max_new × 1.2` 的分数写法）。
pub const LLM_CLIENT_TIMEOUT_SCALE_NUM: u64 = 6;

/// 生成超时派生因子的分母。
pub const LLM_CLIENT_TIMEOUT_SCALE_DEN: u64 = 5;

/// 健康探针自身的预算（秒）：探针不吃生成档的预算。
pub const LLM_CLIENT_PROBE_BUDGET_S: u64 = 2;

/// 启动期就绪预算（秒）：从拉起推理服务进程到 `/health` 首次应答的上限。
///
/// 与运行期探针预算 [`LLM_CLIENT_PROBE_BUDGET_S`] **不是同一个数**：进程启动要 mmap
/// 22.86 GB 的 NVFP4 GGUF 并规划分层驻留，与「一次 2 s 健康探针」不同量级，故单列一个预算。
///
/// **口径（换轨后）**：GGUF **mmap + 分层装载**（权重为基线、驻留集分层），**不是**旧口径的
/// 「14 GB 权重一次性载入」（迁移面 R11：`_work/infrapivot/arch-flint.md:449`；新口径正文
/// `03-推理后端与客户端.md:189`；启动序口径 `_work/infrapivot/arch-flint.md:214` M9）。
///
/// **取值待实测**：本轮未实际加载模型，缺一次真实启动耗时样本（`_work/infrapivot/arch-flint.md:247`
/// 「本机未实测装载耗时」、`:507` 的 C2「本机装载耗时 / 就绪耗时」不可判定）。
pub const LLM_CLIENT_READY_BUDGET_S: u64 = 600;

/// 流式分片空闲上限（秒）：**不**配成 `ClientBuilder::timeout`，只作分片级预算。
pub const LLM_CLIENT_IDLE_TIMEOUT_S: u64 = 90;

/// 控制面卸载的等待预算（秒）：`POST <control>/models/unload` 的**协议级等待**上限。
///
/// **定义点唯一性**：定义点在本文件（`03:194`：「定义点同样在 `kernel_schema::tuning`，
/// 本件与 `llm_client` 都不写字面量」）；`llm_client` 与 `app` 只 `use`，不得就地写字面量。
pub const UNLOAD_BUDGET: u64 = 330;

/// 控制面前缀常量（**客户端侧的唯一真源**：定义点唯一在 `kernel_schema::tuning`）。
pub const CONTROL_PREFIX: &str = "/control";

/// 控制面：装入 / 重配驻留的**完整路径**（`CONTROL_PREFIX` + `/models/load`）。
///
/// **前缀与完整路径的一致性由编译期断言守住**（见本节末的三条 `const _` 断言）：三条完整
/// 路径必须逐字以 [`CONTROL_PREFIX`] 开头 ⇒ 前缀仍是唯一真源，完整路径只是它的展开。
pub const CONTROL_MODEL_LOAD_PATH: &str = "/control/models/load";

/// 控制面：卸载模型实例的**完整路径**（`CONTROL_PREFIX` + `/models/unload`）。
pub const CONTROL_MODEL_UNLOAD_PATH: &str = "/control/models/unload";

/// 控制面：调整显存保留量的**完整路径**（`CONTROL_PREFIX` + `/vram`）。
pub const CONTROL_VRAM_PATH: &str = "/control/vram";

/// 常量期的「以某前缀开头」判定（`str::starts_with` 不是 const 可用的）。
///
/// `&str` 的 `==` / `starts_with` 在 const 上下文不可用 ⇒ 自写一个字节级判定（长度 + 逐字节
/// 比较）。只服务本节末的三条编译期断言。
const fn starts_with(text: &str, prefix: &str) -> bool {
    if prefix.len() > text.len() {
        return false;
    }
    let (bytes, head) = (text.as_bytes(), prefix.as_bytes());
    let mut index = 0;
    while index < head.len() {
        if bytes[index] != head[index] {
            return false;
        }
        index += 1;
    }
    true
}

/// 三条控制面完整路径必须逐字以 [`CONTROL_PREFIX`] 开头（编译期断言）。
const _: () = assert!(starts_with(CONTROL_MODEL_LOAD_PATH, CONTROL_PREFIX));
const _: () = assert!(starts_with(CONTROL_MODEL_UNLOAD_PATH, CONTROL_PREFIX));
const _: () = assert!(starts_with(CONTROL_VRAM_PATH, CONTROL_PREFIX));

// ============================================================================
// ============================================================================

/// 短 clip 上限（字）：参照实现 `decon/evref.py:23` 的 `EV_CLIP_MAX = 30`（用户裁定 ≤30 字）。
///
/// 模块内脏值：规格 §3 `core/evref.rs` 的公开面只有行结构与那个 `pub fn`，上限是行结构的
/// 内部判据，不另立公开常量。
pub const CLIP_MAX: usize = 30;

/// 编号位的最大字数：参照实现 `decon/evref.py:24` 的正则片段 `［^\［\］］{1,24}`。
pub const NO_MAX: usize = 24;

/// 摘要字节宽（sha256）。
pub const DIGEST_LEN: usize = 32;

/// 字段面覆盖率口径：指纹字段必须全在场（缺一即不合格）。
pub const COVERAGE: f64 = 1.0;

/// 多数表决口径：胜出者须**过**半数（严格过半，不与半数同票）。
pub const MAJORITY: f64 = 0.5;

/// 默认租约期限（毫秒）：取得锁时的默认期限。
pub const DEFAULT_TTL_MS: u64 = 60_000;

/// 断点节流常数：每 8 窗一落。
pub const DUMP_EVERY: u32 = 8;

/// 断点节流常数：或 60 秒一落（双判据先到先开）。
pub const DUMP_SECS: u64 = 60;

/// 并发宽度缺省值。
pub const POOL_WIDTH: usize = 8;

/// 断点通道容量（有界通道的背压面）。
pub const CHANNEL_CAP: usize = 64;

// `DEPTH_CAP`（原值 5，`decon::extract::prescan` 的旧私有副本）**已删除**：
// 它与 `MAX_CYCLE_DEPTH`（同为 5）是「同义重名」——两个名字指同一个值，不是两个可调项。
// 单源纪律要求一个值只留一个名字；代码侧 `DEPTH_CAP` 零引用，故连同规格登记行一并删。
// 深度上限的唯一名字是 [`MAX_CYCLE_DEPTH`]（`decon::pipeline::pipeline` 的公开单点）。

/// 标准字窗：单窗字符数上界（字符位，不是字节）。
pub const DECON_WINDOW_CHARS: u32 = 4310;

/// 证据索引判据的规模自变量：夹具规模下限。
///
/// 唯一定义点在本模块——判据由 `decon` 自己的测试执行，而 `decon` 的依赖表里没有
/// `tools`（禁止 7：任何 crate → `tools`），常量若落在 `tools::perf_gates`，判据的引用方
/// 取不到（规格 §11.13.17 的常量理由条）。
pub const PERF_INDEX_MIN_ATOMS: usize = 5000;

/// 证据索引判据的耗时自变量：单次查询的毫秒上限（与 `PERF_INDEX_MIN_ATOMS` 成对）。
pub const PERF_INDEX_QUERY_MS: u64 = 10;

/// 可比字面的最小长度（字）：短于此不判在场。
pub const MIN_COMPARABLE: usize = 4;

/// 深度上限：模块级 `const`，**不读** env / 配置 / 请求参数。
pub const MAX_CYCLE_DEPTH: u8 = 5;

/// 单轮最大新 token 数。
pub const DECON_P4_PSYCHE_MAX_NEW: u32 = 512;

/// `af_world` 文件缝的版本号（生产侧单源，恒为 1）。
pub const AF_WORLD_VERSION: i64 = 1;

/// 单批的 `max_new` 上限（每批至多一个标准字窗，引语按条计）。
pub const DECON_PSYCHE_MAX_NEW: u32 = 1200;

/// 窗界吸附的容差占名义窗长的百分比（分子）。
pub const DECON_WINDOWS_SNAP_TOL_NUM: u32 = 15;

/// 窗界吸附的容差占名义窗长的百分比（分母）。
pub const DECON_WINDOWS_SNAP_TOL_DEN: u32 = 100;

/// 吸附后最小步长的除数（最小步长 = 名义窗长 / 该值）。
pub const DECON_WINDOWS_MIN_STEP_DIV: u32 = 3;

/// 心理判定缺省轮次上限（三轮）。
pub const DECON_P4_PSYCHE_DEFAULT_MAX_ROUNDS: u32 = 3;

/// 心理判定的信息量阈值（各条 `information` 均值 ≥ 此值才算达标）。
pub const DECON_P4_PSYCHE_DEFAULT_THRESHOLD: f64 = 0.5;

/// 主张审计的轮次上限（一轮）。
pub const DECON_P4_PSYCHE_AUDIT_MAX_ROUNDS: u32 = 1;

/// 双轴分级的「强」置信阈（`conf ≥` 该值判 `Strong`）。
pub const DECON_P4_PSYCHE_CONF_STRONG: f64 = 0.85;

/// 双轴分级的「中」置信阈（`conf ≥` 该值判 `Medium`）。
pub const DECON_P4_PSYCHE_CONF_MEDIUM: f64 = 0.6;

/// 信息量轴判「强」的非空 evidence 条数下限。
pub const DECON_P4_PSYCHE_EVIDENCE_STRONG_N: usize = 3;

/// 信息量轴判「中」的非空 evidence 条数下限。
pub const DECON_P4_PSYCHE_EVIDENCE_MEDIUM_N: usize = 1;

/// 名字态的字数下界（含）。
pub const DECON_ALIAS_GATE_NAME_LEN_MIN: usize = 2;

/// 名字态的字数上界（含）。
pub const DECON_ALIAS_GATE_NAME_LEN_MAX: usize = 16;

/// 同族换字（OCR 错字对）的最小字数。
pub const DECON_ALIAS_GATE_OCR_MIN_LEN: usize = 3;

/// 标点连跑成一条可疑区间的最小长度。
pub const DECON_OCR_TYPO_RUN_MIN: usize = 3;

/// 判正但引用无一在场时的置信封顶（降为 partial）。
pub const DECON_P5_VERIFY_NO_CITE_CONF_CAP: f64 = 0.5;

// ============================================================================
// ============================================================================
//
// **节的先后按「数据流动顺序」，不按 Cargo 依赖顺序**：本节排在 [7] world_mech 之前，
// 尽管 `world_asm/Cargo.toml` 依赖 `world_mech`（用了它的类型与推演函数）。
// 理由：数据流是「先把世界装配起来（asm）→ 再逐回合推演（mech）」，装配在前。
// 两者是**同一阶段的两步**，不是上下游两个阶段；本文件的排序服务于「改参数时按运行顺序找」，
// 不服务于依赖拓扑（依赖拓扑由 Cargo 保证）。

/// 装配初值：起始回合号。
pub const START_TURN: i64 = 0;

// ============================================================================
// ============================================================================

/// 防御机制条数的低档阈（参照实现 `worldsim/agents.py:82` 的 `_DEFENSE_COUNT_LOW = 2`：
/// v3 逐字语义常量，非可调）。
pub const DEFENSE_LOW: usize = 2;

/// 判定链步数（四步）：每档槽数的下界（`04-世界推演.md:428`、`:439`）。
///
/// 与 `kernel_engine::schedule::JUDGE_STEPS`（L2 的同名常量）与
/// `Step::ALL``len()` 同值；本模块是 L0 契约层，不向下依赖 L2，故在此自持该字面，
/// 由判定链侧断言两侧相等。
pub const WORLD_MECH_JUDGE_STEPS: u64 = 4;

/// 世界观判据的尾串字数帽（参照实现 `worldsim/consistency.py:106` 的 `_WORLD_TAIL`）。
pub const WORLD_TAIL: usize = 8;

/// 人物判据的尾串字数帽（参照实现 `worldsim/consistency.py:138` 的 `_OOC_TAIL`）。
pub const OOC_TAIL: usize = 6;

/// 地名最短字数（参照实现 `worldsim/consistency.py:90` 的 `_MIN_PLACE_LEN`）。
pub const MIN_PLACE_LEN: usize = 2;

/// 证据摘录字数帽（参照实现 `worldsim/consistency.py:76` 的 `_EVID_CAP`）。
pub const EVID_CAP: usize = 60;

/// 判定面的采样温度（占位；规格未给该键）。
pub const WORLD_MECH_JUDGE_TEMPERATURE: f64 = 0.0;

/// 判定面的单次生成上限（占位；规格未给该键）。
pub const WORLD_MECH_JUDGE_MAX_NEW: u32 = 512;

/// 缓存版本号（落盘版本面；键派生式在 L1 `kernel_schema::cache`）。
pub const CACHE_VERSION: u8 = 1;

/// 失败行的值截长（参照实现 `worldsim/llmcache.py:58` 的 `_EXC_VALUE_CAP`）。
pub const FAILED_VALUE_CAP: usize = 200;

/// 书载「天黑」的折算值（全暗）。
pub const DARK: f64 = 0.0;

/// 书载「天亮」的折算值（缺省天光）。
pub const DAYLIGHT: f64 = 0.55;

/// 视线最大步数（`sight.yaml` 的 `sight_range` 键值 60）。
pub const SIGHT_RANGE: usize = 60;

/// 站尘压视距系数（`sight.yaml` 的 `sight_dust_damp` 键值 0.85）。
pub const SIGHT_DUST_DAMP: f64 = 0.85;

/// 尘墙阈值（`sight.yaml` 的 `dust_block` 键值 225）：浓到这份上等于一堵尘墙。
pub const DUST_BLOCK: u8 = 225;

/// 强度曲线的幂次（正弦半周 + 幂次，禁改面；对照 `worldsim/weather.py:79` 的 `_LEVEL_POW`）。
pub const LEVEL_POW: f64 = 1.2;

/// 尘带形的幂次（禁改面；对照 `worldsim/weather.py:80` 的 `_BAND_POW`）。
pub const BAND_POW: f64 = 1.5;

/// 尘带形的半幅（`0.5 + 0.5·cos`；对照 `worldsim/weather.py:82` 的 `_HALF`）。
pub const BAND_HALF: f64 = 0.5;

/// 尘满档（u8 域满值；对照 `worldsim/weather.py:83` 的 `_FULL`）。
pub const DUST_FULL: f64 = u8::MAX as f64;

/// 平静门限（强度 ≤ 此值全层保底尘；对照 `worldsim/weather.py:86` 的 `_STORM_ON`）。
pub const STORM_ON: f64 = 0.01;

/// 层号探测下界（`kernel_engine::space::Space` 无层枚举读口，见模块头注「层枚举缺口」）。
pub const LAYER_SCAN_MIN: i32 = -8;

/// 层号探测上界（同上）。
pub const LAYER_SCAN_MAX: i32 = 8;

/// 风向横分量（本 crate 的天气不持抽序面，风向取固定东向；对照 `worldsim/weather.py:41-42`）。
pub const WIND_X: f64 = 1.0;

/// 风向纵分量（同上）。
pub const WIND_Y: f64 = 0.0;

/// 初相位（本 crate 无抽序面 ⇒ 相位恒零）。
pub const PHASE0: f64 = 0.0;

// ============================================================================
// ============================================================================

/// 引语体的最小字符数（含）。
pub const DIALOGUE_BODY_MIN: usize = 2;

/// 引语体的最大字符数（含）。
pub const DIALOGUE_BODY_MAX: usize = 500;

/// 载荷短截 / 超长闸的缺省长度帽。
pub const INPUT_CAP: usize = 300;

/// 命中片段的最小字数（实质字数的地板）。
pub const NARRATIVE_PRIMITIVES_TEXTNORM_MIN_CHARS: usize = 2;

/// 命中片段的最小字数取「期望长度的一半」时的除数。
pub const NARRATIVE_PRIMITIVES_TEXTNORM_HALF_DIV: usize = 2;

// ============================================================================
// ============================================================================

/// 尾缓存容量：参照实现 `_rows_cached(last_n=20000)` 的口径。
pub const TAIL_CAP: usize = 20_000;

/// 结果条数上限：按行动计数排序后取前 5（spec:243）。
pub const TOP_N: usize = 5;

/// 知识压缩的字符预算：**全仓唯一定义处**，不读环境变量。
pub const KB_CHAR_BUDGET: usize = 2000;

/// 上下文窗口半径（字）：引语前后多远内的提及算候选说话人。
pub const NARRATIVE_CORE_WINDOW_CHARS: usize = 160;

/// 同说话人互证的最大引语间隔（字）：超过这个跨度就不是「同一个人在继续说」。
///
/// 参照实现 `storygen/quote_attr.py:38` 的 `SAME_SPEAKER_GAP = 320`。
pub const SAME_SPEAKER_GAP: usize = 320;

/// 问答轮替的间距帽（字）：问句后的回应引语归属「被问者」。
///
/// 参照实现 `storygen/quote_attr.py:40` 的 `QA_GAP = 400`。
pub const QA_GAP: usize = 400;

/// 说话动词与引语之间的最大间隔（字）。
///
/// 参照实现 `storygen/quote_attr.py:109` 的 `_VERB_GAP = 12`。
pub const VERB_GAP: usize = 12;

/// 名字与其后说话动词之间允许夹的动作小拍的最大长度（字）。
///
/// 参照实现 `storygen/quote_attr.py:145` 的 `len(_gap_txt) > 6` 门槛。
pub const BEAT_GAP_CHARS: usize = 6;

/// 动作小拍的扫描跨度（字）。
///
/// 参照实现 `storygen/quote_attr.py:138` 的 `text［name_end:name_end + 10］`。
pub const BEAT_CHARS: usize = 10;

/// 名字前后的头部/尾部扫描跨度（字）。
///
/// 参照实现 `storygen/quote_attr.py:132` / `:152` 的 4 字窗口。
pub const HEAD_CHARS: usize = 4;

/// 候选唯一的置信度。
pub const CONF_CANDIDATE: f64 = 0.9;

/// 说话人模式的置信度。
pub const CONF_PATTERN: f64 = 0.85;

/// 问答轮替的置信度。
pub const CONF_QA: f64 = 0.8;

/// 同说话人互证的置信度。
pub const CONF_SAME: f64 = 0.8;

/// 代词全局推断的置信度。
pub const CONF_GLOBAL: f64 = 0.7;

/// 任务层的采样温度（统一口径）。
pub const NARRATIVE_CORE_OVERRIDES_TEMPERATURE: f64 = 0.2;

/// 任务层的单次生成上限（token）。
pub const NARRATIVE_CORE_OVERRIDES_MAX_NEW: u32 = 2048;

/// 百分比保留一位小数的刻度（乘除同一值即「四舍五入到 0.1 百分比」）。
pub const NARRATIVE_CORE_PROBABILITY_DECIMALS: f64 = 10.0;

// ============================================================================
// ============================================================================

/// 单场战斗的回合预算上限（预算闸的闸值面）。
pub const ROUND_BUDGET: u32 = 24;

/// 参战者的起始体力。
pub const START_HP: f64 = 100.0;

/// 单次命中的伤害下界（含）。
pub const MIN_DAMAGE: f64 = 12.0;

/// 单次命中的伤害上界（不含）。
pub const MAX_DAMAGE: f64 = 28.0;

/// 渲染这一战所用的采样温度（缓存键的占位符之一）。
pub const NARRATIVE_AGENT_COMBAT_TEMPERATURE: f64 = 0.7;

/// 渲染这一战所用的生成上限（缓存键的占位符之一）。
pub const NARRATIVE_AGENT_COMBAT_MAX_NEW: u32 = 512;

/// 预演局数的上界（限额闸的闸值面）。
pub const MAX_SAMPLES: usize = 20_000;

/// 预演局数的下界（含）。
pub const MIN_SAMPLES: usize = 1;

/// 单局回合数的下界（含）。
pub const MIN_ROUNDS: u32 = 1;

/// 判定重试总次数（含首次）。
pub const ATTEMPTS: u32 = 3;

/// 请求侧采样温度。
pub const NARRATIVE_AGENT_PERSONA_TEMPERATURE: f64 = 0.2;

/// 请求侧生成上限（token）。
pub const NARRATIVE_AGENT_PERSONA_MAX_NEW: u32 = 1024;

/// 请求侧采样温度。
pub const NARRATIVE_AGENT_PERSONALITY_EVOLUTION_TEMPERATURE: f64 = 0.2;

/// 请求侧生成上限（token）。
pub const NARRATIVE_AGENT_PERSONALITY_EVOLUTION_MAX_NEW: u32 = 512;

/// 请求侧采样温度。
pub const NARRATIVE_AGENT_PSYCHE_CONF_TEMPERATURE: f64 = 0.2;

/// 请求侧生成上限（token）。
pub const NARRATIVE_AGENT_PSYCHE_CONF_MAX_NEW: u32 = 512;

// ============================================================================
// ============================================================================

/// 小数位常量：写入路径按 `ND` 位取整（§8.5「小数位 `const ND: u32 = 10`」）。
///
/// `const` 无地址，不受 §4.0「模块级只读登记表」约束。
pub const ND: u32 = 10;

/// 比例帽的百分比（参照实现 `storygen/sim/dialogue.py:26`：30%）。
pub const PCT: u32 = 30;

/// 比例帽的下限（参照实现 `SAID_CAP_LO = 55`）。
pub const LO: i64 = 55;

/// 比例帽的上限（参照实现 `SAID_CAP_HI = 233`）。
pub const HI: i64 = 233;

/// 每说一句的张力抬升步长（**待定口径**：§3 未给 `tension` 的演化公式）。
pub const TENSION_STEP: f32 = 0.1;

/// 导演层判据常量：`is_major` 行的显著度下限（唯一定义点；§1.6 与 §8.3 的表只按名引用）。
pub const MAJOR_FLOOR: f32 = 0.80;

/// 导演层判据常量：窗口的最小回合跨度（唯一定义点）。
pub const MIN_TURNS: u8 = 2;

/// 导演层判据常量：窗口的最大回合跨度（唯一定义点）。
pub const MAX_TURNS: u8 = 8;

/// 强调 / 镜头人物的名额：三个单点字面（§8.3「强调」与「镜头人物轮转」两段都写「取 3 名」）。
/// 私有：名额不是公开接口，只在本模块两处使用。
pub const FACES: usize = 3;

/// 镜头选取的上限：候选 > 16 时按策略取 16 条（§8.3「入选」段）。私有：上限不是公开接口，
/// 只有 `select_camera` 一处使用，字面因此只此一份。
pub const CAMERA_CAP: usize = 16;

/// 生成即泄压的固定幅度：越阈生成目标后，对应供给量抬升这一数量。
pub const RELIEF: f32 = 0.1;

/// PPR 的迭代上限（收敛判据之外的兜底；不参与任何业务口径）。
pub const MAX_ITER: usize = 200;

/// 收敛阈值：相邻两轮 L1 差小于该值即停。
pub const TOL: f64 = 1e-12;

/// 优先级默认值：`NaN` 归此值（越界的强度会让排序键失去单源），也是 `repair_state` 的钳制口。
pub const PRIORITY_DEFAULT: f32 = 0.5;

/// 每次激活对有效权重的增益（§8.4 `effective_weight` 的最小口径，待定项见方法文档）。
pub const BETA: f32 = 0.02;

/// 凝缩的去重键宽度（字符数）：同键的素材只留首条（python `core［:6］` 同宽，
/// `storygen/sim/lacan.py:98-103`）。
pub const KEY_WIDTH: usize = 6;

/// 凝缩片段的宽度（字符数）：python `core［:10］`（`storygen/sim/lacan.py:103`）。
pub const PIECE_WIDTH: usize = 10;

/// 凝缩的最小素材长度（字符数）：更短的素材没有可压缩的实词片段
/// （python `len(t) < 4`，`storygen/sim/lacan.py:92`）。
pub const MIN_MATERIAL: usize = 4;

/// 移置结果的字数上限（字符数）：python `t［:60］`（`storygen/sim/lacan.py:116`）。
pub const SHIFT_LIMIT: usize = 60;

/// BM25 词频饱和参数 `k1`。
pub const K1: f64 = 1.2;

/// BM25 文档长度归一参数 `b`（同上，取标准值 `0.75`）。
pub const B: f64 = 0.75;

/// 文档长度的下限：避免 `avgdl == 0` 时除零（空索引不出现在打分路径上）。
pub const MIN_DL: f64 = 1e-6;

/// 词法分的融合权重。
pub const W_BM25: f64 = 0.30;

/// 实体命中分的融合权重（理由见 `W_BM25`）。
pub const W_ENT: f64 = 0.15;

/// 两档去重的「直接合」阈值：相似度 `>=` 此值即免 LLM 直接合并。
pub const TIER_AUTO: f64 = 0.92;

/// 两档去重的灰度下界：相似度落在 `［TIER_GRAY, TIER_AUTO)` 才送 LLM（临界区）。
pub const TIER_GRAY: f64 = 0.70;

/// 查询长度的宽字符权重上限（超上限即判「过长」）。
pub const QUERY_MAX_WEIGHT: f32 = 400.0;

/// 两个独立字面之一：字符预算。
pub const CHAR_BUDGET: usize = 2000;

/// 两个独立字面之二：单行字符上限。
pub const LINE_CAP: usize = 120;

/// 成文的采样温度（§8.7 只规定「恰一次 `chat_json`」，未固定温度）。
pub const NARRATIVE_SIM_NARRATOR_TEMPERATURE: f64 = 0.8;

/// 单次成文的产出上限下界（`max_new` 由输入长度推导，不写死一个值）。
pub const MIN_NEW: u32 = 256;

/// 单次成文的产出上限上界。
pub const NARRATIVE_SIM_NARRATOR_MAX_NEW: u32 = 1024;

/// 常态基线推导的采样温度（`world.baseline` 位点）。
pub const NARRATIVE_SIM_WORLDMODEL_TEMPERATURE: f64 = 0.0;

/// 常态基线推导的单次产出上限（`world.baseline` 位点）。
///
/// 原定义：`crates/narrative_sim/src/worldmodel.rs:415`（原为内联实参 `max_new: 512`）。
/// 六域 × 每域至多 4 条 × 每条至多 120 字 ≈ 2880 字符，中文约 1 token/字 ⇒ 512 偏紧；
/// 本轮只把内联值迁入单源、**不改数值**（改数值属行为变更，须单独验证）。
pub const NARRATIVE_SIM_WORLDMODEL_MAX_NEW: u32 = 512;

/// 滞后停滞的下限（连续无进展回合数达到它才算「停滞」）。
///
/// 单源阈值（参照实现 `storygen/sim/planning.py:211-217` 的 `stall_limit=3`）。
pub const STALL_LIMIT: u8 = 3;

/// 防抖下限（换过计划后的最短观察回合数）。
///
/// 单源阈值（参照实现 `storygen/sim/planning.py:211-217` 的 `debounce=2`）。
pub const DEBOUNCE: u32 = 2;

/// 口误成立的蓄积下限：无意识蓄积低于此值时不发生口误回归。
pub const SLIP_FLOOR: f32 = 0.3;

/// 单次族检索的候选条数上限（旧实现 `RETRIEVE_LIMIT`）。
///
/// `const` 无地址，不受 §4.0 只读登记表约束。
pub const TOP_K: usize = 8;

/// 规划预算（旧实现 `default_planner` 缺省 `max_iteration = 3`）。
///
/// 预算之外的规划步骤不消失，而是以 `Step::Skipped` 显式出现——旧实现
/// `steps［:max_iteration］` 的静默截断正是本模块要修掉的那一处。
pub const MAX_ITERATION: usize = 3;

/// 短查询兜底的长度阈值（按**字符数**计，不按字节；旧实现用 `len(q) < 12`）。
pub const SHORT_QUERY: usize = 12;

/// 非 CJK 字符的 token 折算分母：4 个非 CJK 字符记 1 个 token（旧实现 `_tokens` 的粗版口径）。
pub const LATIN_PER_TOKEN: f32 = 4.0;

/// 存储尾部这么多条**永远不压**（保持原文 `Compression::Raw`）。
///
/// 硬要求 1（§11.11.1）：最新上下文必须保持逐字原文，不允许被摘要或合并；这 16 条也
/// 不计入 `Report::compressed`。`const` 无地址，不受 §4.0 只读登记表约束。
pub const RECENT_RAW_KEEP: usize = 16;

/// 一级压缩（`Compression::Summarized`）保留的字符数：逐条截到这么长。
pub const SUMMARY_CHARS: usize = 60;

/// 二级压缩（`Compression::Merged`）合并后的字符数上限。
pub const MERGED_CHARS: usize = 40;

/// 图增强打分的 PPR 阻尼系数（`graphops::Graph::ppr` 的 `alpha`）。
pub const PPR_ALPHA: f32 = 0.85;

// `NOON_HOUR`（原值 12.0）**不在本件**：它是 `HOURS_PER_DAY / 2.0` 这种**公式派生值**。
// 不放类型 / 函数 / 派生式」——派生式豁免、留在消费模块。
// 定义点：`narrative_sim::worldmodel`（该模块是该值的唯一消费方）。

/// 无气候事实时的中性温度档。
pub const NEUTRAL: f32 = 0.5;

/// 同步适配的轮询上限（超过即判「未就绪」）。
pub const MAX_POLLS: usize = 1024;

/// 天光曲线的白昼起时（`6.0` 时前天光为零）。
pub const NARRATIVE_SIM_WORLDMODEL_DAY_START_HOUR: f64 = 6.0;

/// 天光曲线的白昼止时（`18.0` 时后天光为零）。
pub const NARRATIVE_SIM_WORLDMODEL_DAY_END_HOUR: f64 = 18.0;

// `NARRATIVE_SIM_WORLDMODEL_DAY_HALF_SPAN`**不在本件**：它是
// `02-crate与目标文件.md:498`「本件只放 `const`，不放派生式」豁免、留在消费模块。
// 定义点：`narrative_sim::worldmodel`（该模块是该值的唯一消费方）。

/// 记忆分里一个 ASCII 词 / 数字串的权重。
pub const NARRATIVE_SIM_MEMSCORE_LATIN_WEIGHT: f64 = 0.5;

/// 记忆分取整的刻度（半个单位为一格）。
pub const NARRATIVE_SIM_MEMSCORE_ROUND_GRID: f64 = 2.0;

/// 知识条目被压缩时权重的折半系数。
pub const NARRATIVE_SIM_KNOWLEDGE_COMPRESS_WEIGHT: f32 = 0.5;

/// 心理动力学「正性 − 波动」口径里波动项的权重。
pub const NARRATIVE_SIM_PSYCHODYNAMICS_VOLATILITY_WEIGHT: f32 = 0.5;

/// 态度注记折算幅度时的十位刻度（长度取模到十位，幅度按十分之一计）。
pub const NARRATIVE_SIM_DRIVES_MAG_SCALE: u16 = 10;

/// 计划进展净值每拍的增减步长。
pub const NARRATIVE_SIM_PLANNING_PROG_STEP: f32 = 1.0;

/// 成文产出上限推导的「字符数 ÷ 每 token 字符数」除数。
pub const NARRATIVE_SIM_NARRATOR_CHARS_PER_TOKEN: usize = 4;

// ============================================================================
// ============================================================================

/// 网格边长：坐标取自 `0..GRID` 的整数格（参照实现 `locate` 的 `grid=64`）。
pub const GRID: u64 = 64;

/// 同址聚邻的抖动半径：住同一地点的人落在 ±`SPREAD` 格内（参照实现 `locate` 的 `spread=3`）。
pub const SPREAD: u64 = 3;

/// 每条章级事件的容量权重（字数，`05-涌现叙事与小说构造.md:456`）。
pub const CAPACITY_PER_EVENT: u32 = 400;

/// 每条冲突的容量权重（字数，`05-涌现叙事与小说构造.md:456`）。
pub const CAPACITY_PER_CONFLICT: u32 = 500;

/// 每个转折的容量权重（字数，`05-涌现叙事与小说构造.md:456`）。
pub const CAPACITY_PER_TURN: u32 = 600;

/// 每场对白的容量权重（字数，`05-涌现叙事与小说构造.md:456`）。
pub const CAPACITY_PER_DIALOGUE: u32 = 300;

/// 基础叙事容量（字数，`05-涌现叙事与小说构造.md:456`）。
pub const CAPACITY_BASE: u32 = 400;

/// 单次维度判定的生成上限（token）。
pub const NOVEL_CONSTORY_MAX_NEW: u32 = 1024;

/// 采样温度：一致性判定要可复现的确定性（同输入同结论）。
pub const NOVEL_CONSTORY_TEMPERATURE: f64 = 0.0;

/// 送裁正文的字数上限（参照实现 `storygen/constory.py:33` 的 `max_chars = 12000`）。
///
/// 按字符边界裁剪（`char_indices` 找第一个越界处），不按字节下标硬切。
pub const TEXT_CAP: usize = 12_000;

/// （原文件此处无文档注释；语义见原定义处 `crates/novel/src/constory.rs:156`。）
pub const NOVEL_CONSTORY_SPAN: u32 = 1u32 << 16;

/// （原文件此处无文档注释；语义见原定义处 `crates/novel/src/constory.rs:157`。）
pub const NOVEL_CONSTORY_FACTOR: f32 = (1u32 << 16) as f32;

/// 条目描述片段的字符上限（参照实现 `storygen/dossier.py:126` 的 `desc［:70］`）。
pub const NOVEL_DOSSIER_DESC_CAP: usize = 70;

/// 世界观层的条目描述片段字符上限（**独立可调项**，不是 `NOVEL_DOSSIER_DESC_CAP` 的别名）。
///
/// 两处都把同一条目描述裁到同一长度后写成 `  {key}: {clipped}`，但语义不同（本项是世界观层
/// patch，那件是状态卡 patch）⇒ 各留一个名字、各自可调。
///
/// 原定义：`crates/novel/src/worldlayers.rs:325`（原常量名 `DESC_CAP`，原值 `70`）。
pub const NOVEL_WORLDLAYERS_DESC_CAP: usize = 70;

/// 升级阈值：同一漂移第 3 次出现 → severity 升一级（参照 `storygen/drift.py:76`）。
///
/// 私有：阈值是实现细节，不是本模块的公开面（规格的函数面只有三个方法，`novel.md:822-722`）。
pub const ESCALATE_AT: usize = 3;

/// 细节的字符上限（参照实现按 60 字截，`storygen/drift.py:126`）。
pub const DETAIL_CAP: usize = 60;

/// 逾期章数上限：到期后超过这么多章仍未兑现即判 `Dropped`（`storygen/foreshadow.py:18`）。
pub const MAX_LATE: u32 = 4;

/// 埋设后的默认兑现窗口（章）：`due_at = 埋设章 + DUE_WINDOW`（`storygen/foreshadow.py:126`）。
pub const DUE_WINDOW: u32 = 3;

/// id 的 hex 长度（内容派生 id 的取值宽度；不随机）。
pub const NOVEL_FORESHADOW_ID_LEN: usize = 16;

/// 单次提议的候选上限（`storygen/foreshadow.py:47` 的 `［:6］`）。
pub const PLANT_CAP: usize = 6;

/// 单次生成的 token 上限（参照实现 `storygen/polish.py:289` 的 `cap=2048`）。
pub const NOVEL_POLISH_MAX_NEW: u32 = 2048;

/// 采样温度。
pub const NOVEL_POLISH_TEMPERATURE: f64 = 0.7;

/// 最多打回轮数（`05-涌现叙事与小说构造.md:407`；参照实现 `storygen/polish.py:28`）。
pub const MAX_REWRITES: u8 = 2;

/// 得分阈值（`05-涌现叙事与小说构造.md:407`；参照实现 `storygen/polish.py:29`）。
pub const SCORE_THRESHOLD: f32 = 0.7;

/// 薄稿长度下限（参照实现 `storygen/polish.py:358` 的 `floor: int = 200`）。
pub const THIN_FLOOR: usize = 200;

/// 句长样本的最少句数：少于此数 CV 不可判（参照实现 `storygen/prose_signals.py:47`）。
pub const BURSTINESS_MIN_SENTS: usize = 4;

/// 复读 n-gram 的窗口长度（参照实现 `storygen/prose_signals.py:78` 的 `n=8`）。
pub const NGRAM: usize = 8;

/// 一个 n-gram 计为「复读」的最少出现次数（参照实现同行的 `min_count=2`）。
pub const NGRAM_MIN_COUNT: usize = 2;

/// 复读种数的报告上限（参照实现取 `most_common(8)` 后 `［:5］`）。
pub const NGRAM_MAX_REPORTED: usize = 5;

/// 句子的最少字数：短于此数的碎片不计入句长样本（参照实现 `:41` 的 `len(s.strip()) >= 4`）。
pub const NOVEL_PROSE_SIGNALS_SENT_MIN: usize = 4;

/// 段的最少字数（参照实现 `storygen/stylechain.py:60` 的 `len(p.strip()) >= 2`）。
pub const NOVEL_PROSE_SIGNALS_PARA_MIN: usize = 2;

/// 千字频率的分子基准（`storygen/stylechain.py:66-67`）。
pub const NOVEL_PROSE_SIGNALS_PER_K: f32 = 1000.0;

/// 文风闭环的段落最少字数（**独立可调项**，不是 `NOVEL_PROSE_SIGNALS_PARA_MIN` 的别名）。
///
/// 两个模块的段落下限参照同一枚旧实现阈值（`storygen/stylechain.py:59-60`），但**语义不同**：
/// 本项判文风闭环的段落长度，`NOVEL_PROSE_SIGNALS_PARA_MIN` 判文风统计的段落口径。
/// 两个都是可调项 ⇒ 各留一个名字、各自可调；不写成别名（别名会让「两个旋钮」变成「一个」）。
///
/// 原定义：`crates/novel/src/stylechain.rs:132`（原常量名 `PARA_MIN`，原值 `2`）。
pub const NOVEL_STYLECHAIN_PARA_MIN: usize = 2;

/// 文风闭环的千字频率分子基准（**独立可调项**，不是 `NOVEL_PROSE_SIGNALS_PER_K` 的别名）。
///
/// 同 [`NOVEL_STYLECHAIN_PARA_MIN`]：参照同一枚旧实现常数（`storygen/stylechain.py:66-67`），
/// 但语义不同、各自可调。
///
/// 原定义：`crates/novel/src/stylechain.rs:141`（原常量名 `PER_K`，原值 `1000.0`）。
pub const NOVEL_STYLECHAIN_PER_K: f32 = 1000.0;

/// 带宽的下限，防上下界重合时除零（参照实现 `storygen/prose_signals.py:113`）。
pub const WIDTH_FLOOR: f32 = 1e-6;

/// 带外严重度的上限（参照实现 `storygen/prose_signals.py:116` 的 `min(3.0, ...)`）。
pub const SEVERITY_CAP: f32 = 3.0;

/// 复读项的风险封顶（参照实现 `storygen/prose_signals.py:139` 的 `min(0.2, ...)`）。
pub const REPEAT_CAP: f32 = 0.2;

/// 每记一种复读的风险增量（参照实现同行的 `0.1 * len(repeats)`）。
pub const REPEAT_PER_ITEM: f32 = 0.1;

/// `u16` 的计数跨度（`65536`），`amount` 的分段基准。
pub const NOVEL_PROSE_SIGNALS_SPAN: usize = 1usize << 16;

/// （原文件此处无文档注释；语义见原定义处 `crates/novel/src/prose_signals.rs:414`。）
pub const NOVEL_PROSE_SIGNALS_FACTOR: f32 = (1usize << 16) as f32;

/// `anchor_span` 的最小命中长度门槛（其内部再取 `max(2, min_len / 2)` 个实质字）。
pub const MIN_ANCHOR: usize = 4;

/// （原文件此处无文档注释；语义见原定义处 `crates/novel/src/reconcile.rs:178`。）
pub const NOVEL_RECONCILE_SPAN: u32 = 1u32 << 16;

/// （原文件此处无文档注释；语义见原定义处 `crates/novel/src/reconcile.rs:179`。）
pub const NOVEL_RECONCILE_FACTOR: f32 = (1u32 << 16) as f32;

/// 请求侧采样温度：复核要可复现，取 0。
pub const NOVEL_REVIEW_TEMPERATURE: f64 = 0.0;

/// 请求侧生成上限（token）。
pub const NOVEL_REVIEW_MAX_NEW: u32 = 512;

/// `basis` 的字符上限：结论行走报告面，说明不必全文（参照实现 `note［:80］` / `［:200］`）。
pub const BASIS_CAP: usize = 200;

/// 长度比护栏默认值（参照实现 `storygen/revision.py:21` 的 `MAX_RATIO = 1.25`）。
pub const MAX_RATIO: f32 = 1.25;

/// 删减帽默认值（参照实现 `storygen/revision.py:22` 的 `REMOVE_CAP = 0.90`）。
pub const REMOVE_CAP: f32 = 0.90;

/// （原文件此处无文档注释；语义见原定义处 `crates/novel/src/revision.rs:329`。）
pub const NOVEL_REVISION_SPAN: u32 = 1u32 << 16;

/// （原文件此处无文档注释；语义见原定义处 `crates/novel/src/revision.rs:330`。）
pub const NOVEL_REVISION_FACTOR: f32 = (1u32 << 16) as f32;

/// 抽取的样本量门槛：短于此字数即拒（参照实现 `storygen/stylechain.py:53-54`）。
///
/// 私有：规格未登记任何公开常量，本模块公开面恰为 `Kind` / `Range` / `Stats` /
/// `Profile` / `Opinion` 五型与三个函数。
pub const MIN_SAMPLE: usize = 200;

/// 检测的默认样本上限（参照实现 `:48` 的 `sample_cap=200_000`）。
pub const DEFAULT_CAP: usize = 200_000;

/// 句子的最少字数（参照实现 `:58` 的 `len(s.strip()) >= 2`）。
pub const NOVEL_STYLECHAIN_SENT_MIN: usize = 2;

/// 中位类的下界比例（`0.6x`）。
pub const MEDIAN_LO: f32 = 0.6;

/// 中位类的上界比例（`1.6x`）。
pub const MEDIAN_HI: f32 = 1.6;

/// 比率类与频率类的上界倍数（`1.5x`）。
pub const RATE_HI: f32 = 1.5;

/// 目标为零时的最小上界松弛，保证目标值落在剖面内（参照实现 `:83`、`:88`）。
pub const SLACK: f32 = 0.005;

/// 比率类在目标为零时的上界（参照实现 `:84` 的 `0.3`）。
pub const RATIO_DEFAULT_HI: f32 = 0.3;

/// 比率类的上界上限：占比不可能超过 1（参照实现 `:83` 的 `min(1.0, ...)`）。
pub const RATIO_CAP: f32 = 1.0;

/// （原文件此处无文档注释；语义见原定义处 `crates/novel/src/stylechain.rs:413`。）
pub const NOVEL_STYLECHAIN_SPAN: usize = 1usize << 16;

/// （原文件此处无文档注释；语义见原定义处 `crates/novel/src/stylechain.rs:414`。）
pub const NOVEL_STYLECHAIN_FACTOR: f32 = (1usize << 16) as f32;

/// 信任匮乏的既有阈值下限（参照实现的 `Drive.NEEDS_THRESHOLDS［"libido_supply"］`，
/// `storygen/template_outline.py:83` 取用；重写版按同名语义取一个常量，私有——规格未列公开面）。
pub const TRUST_FLOOR: f64 = 0.35;

/// 采样温度：裁决要可复现，取确定性档。
pub const NOVEL_WRITERS_ROOM_TEMPERATURE: f64 = 0.0;

/// 单次裁决的产出上限。
pub const NOVEL_WRITERS_ROOM_MAX_NEW: u32 = 1024;

/// 单条问题内容的字符上限（人读一句话，不做无界膨胀）。
pub const ISSUE_CAP: usize = 200;

/// 送审正文的字符上限（超出部分不送审：裁决只看可读长度内的措辞面）。
pub const PAYLOAD_CAP: usize = 20_000;

/// 派生 id 取摘要的前 8 位十六进制（参照实现取 8 位，`storygen/writers_room.py:24-26`）。
pub const NOVEL_WRITERS_ROOM_ID_LEN: usize = 8;

/// 伏笔更新的采样温度（确定性档）。
pub const NOVEL_FORESHADOW_TEMPERATURE: f64 = 0.0;

/// 伏笔更新的单次产出上限（token）。
pub const NOVEL_FORESHADOW_MAX_NEW: u32 = 512;

/// 状态卡 patch 的采样温度（确定性档）。
pub const NOVEL_DOSSIER_TEMPERATURE: f64 = 0.0;

/// 状态卡 patch 的单次产出上限（token）。
pub const NOVEL_DOSSIER_MAX_NEW: u32 = 1024;

/// 状态卡缺省桶的「未命中即移除」阈值。
pub const NOVEL_DOSSIER_MISS_REMOVE: u32 = 3;

/// 状态卡单桶上限（超限按 `misses` 最大者淘汰）。
pub const NOVEL_DOSSIER_CAP: usize = 24;

/// 送进 patch 请求的旧状态卡摘要的字数上限。
pub const NOVEL_DOSSIER_CARD_CONTEXT_CHARS: usize = 2_000;

/// 世界设定 patch 的采样温度（确定性档）。
pub const NOVEL_WORLDLAYERS_TEMPERATURE: f64 = 0.0;

/// 世界设定 patch 的单次产出上限（token）。
pub const NOVEL_WORLDLAYERS_MAX_NEW: u32 = 1024;

/// 修订长度指令的下界占 `max_new` 的百分比（分子）。
pub const NOVEL_REVISION_LO_PCT: usize = 45;

/// 修订长度指令的下界的字数地板。
pub const NOVEL_REVISION_LO_FLOOR: usize = 80;

/// 修订长度指令的上界占 `max_new` 的百分比（分子）。
pub const NOVEL_REVISION_HI_PCT: usize = 90;

/// 修订长度指令的百分比分母。
pub const NOVEL_REVISION_PCT_DEN: usize = 100;

/// 心理分析闸的「蓄积」上限（蓄积低于它且未被激惹时，攻击类闸判违例）。
pub const NOVEL_TEMPLATE_ACCUMULATION_CAP: f64 = 0.5;

/// 人格骨架匹配分的「支撑条数」满分刻度。
pub const NOVEL_TEMPLATE_SUPPORTED_FULL: f64 = 40.0;

/// 人格骨架匹配分的「支撑条数」贡献上限。
pub const NOVEL_TEMPLATE_SUPPORTED_CAP: f64 = 0.5;

/// 可插入循环的连续重复上限（超过它判违例）。
pub const NOVEL_PLOT_CHAIN_MAX_REPEAT: u32 = 2;
// ============================================================================
// ============================================================================

/// 单调序号的重名上限（超出即沿用最后一个序号，不 panic）。
pub const SNAPSHOT_TRIES: u32 = 10_000;

/// 角色起伏幅度（世界单位，画面标定值）。
pub const BOB: f32 = 0.02;

/// 相机缓动的时间常数（秒）：固定步越长，单步收拢比例越大。
pub const EASE_SECS: f32 = 0.25;

/// 打字机速率：每秒显出的字符数（整数毫秒口径：`秒数 = 毫秒 × CHARS_PER_SEC / 1000`）。
///
/// 画面标定值——规格未给速率（`07-画面层.md:335` 只钉死「按 `chars()` 截断」与两个常量来源）。
pub const FACE_BEVY_TEXT_RENDER_CHARS_PER_SEC: u128 = 30;

/// 整秒的毫秒数（速率换算的除子）。
pub const FACE_BEVY_TEXT_RENDER_MILLIS_PER_SEC: u128 = 1_000;

/// 相位窗口的整数毫秒：角色起伏在一个窗口内走完一整圈。
///
/// 画面标定值，不是语义常量——规格只钉死「整数毫秒驱动」（§3.14 裁决），未给窗口长度。
pub const FACE_BEVY_CAMERA_INTERP_PHASE_MILLIS: u128 = 1_000;

/// 决策表为空时的起伏幅度比例（空表取半幅）。
pub const FACE_BEVY_CAMERA_INTERP_EMPTY_HALF: f32 = 0.5;

// ============================================================================
// ============================================================================

/// clap 用法错误的退出码（64 / `EX_USAGE`）。**不进** `Exit` 闭集：2 是配置错误的语义位，
/// 用法错误必须可与之判别（§1.3「命令面」行 `02:403`）。
pub const USAGE_CODE: i32 = 64;

/// 配置装载失败的退出码（`Exit::Config` 的判别值，`10:413`）。
pub const CONFIG_CODE: i32 = 2;

/// 健康探针的采样间隔（秒）。探针节奏常量的唯一定义点（`10:307`；§6.3 与 §11.7.14 只按名引用）。
pub const HEALTH_PROBE_INTERVAL_S: u64 = 30;

/// 连续失败多少次算不健康（`10:308`）。
pub const HEALTH_FAIL_STREAK: u8 = 3;

/// 升华前情摘要的字长上限（取上一章正文前若干字符）。
pub const PREV_SUMMARY_CHARS: usize = 80;

/// 显存采样间隔（秒）：`app::wiring::spawn_vram_probe` 按此间隔调一次 `vram(None)`。
///
/// 值 60 的断言在 `rewrite/crates/app/tests/shutdown.rs:203`。
pub const VRAM_PROBE_INTERVAL_S: u64 = 60;

// ============================================================================
// ============================================================================
//
// 本节**零条目**：`tools` 的依赖面是**零工作区 crate 依赖**（`specs/tools.md:28`：
// 「门禁若链接被检查的 crate，就会随那些 crate 的类型变化而崩，失去独立判据」），
// 故它的三处裸数值可调项（`FAILURE` / `USAGE_FAILURE` / `RECEIPT_ID_LEN`）**不就地**
// 定义在本文件，而在 `tools` crate 各自模块内就地定义，并在
// `refactor-spec-v2/tools/check_tuning.py` 的 `EXEMPT_DECLS` 里**显式登记豁免**。
// 链接 `kernel_schema`，tools 的独立判据地位与 `specs/tools.md` / `00-实施总纲.md` /
// `03-推理后端与客户端.md` / `02-crate与目标文件.md` 的四条依赖陈述同时被破坏。
