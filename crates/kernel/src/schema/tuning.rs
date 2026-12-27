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

/// 夜阈（明暗阈值）：`crate::engine::daylight` 与 `world::mech::sight` 共用同一 const（值 0.12）。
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
// 定义点与旧路径再导出：`crate::engine::rng`（`pub use` 保持 `crate::engine::rng::RNG_STATE_INTS`
// 引用路径不变）。本文件只放基准值 [`N`]。

/// 状态字个数（状态数组的维）。
pub const N: usize = 624;

/// 回火的混合参数 `M`。
pub const M: usize = 397;

/// 派生版本号。改动会改变所有既有种子下的随机序列。
pub const RNG_DERIVE_VERSION: u32 = 1;

/// 判定链步数：四步（`Classify` / `Cause` / `Consequences` / `Agency`）。
///
/// 与 `world::mech::judge::Step::ALL.len()` 相等，由 world_mech 侧断言钉住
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

/// 客户端缺省端口（§6.6 / §6.2：`client` 的关键类型之一）。
pub const DEFAULT_PORT: u16 = 8080;

/// 缺省重试次数（§6.10：`retries` 缺省 2）。
pub const DEFAULT_RETRIES: u8 = 2;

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
/// **定义点唯一性**：定义点在本文件（`03:194`：「定义点同样在 `crate::schema::tuning`，
/// 本件与 `llm_client` 都不写字面量」）；`llm_client` 与 `app` 只 `use`，不得就地写字面量。
pub const UNLOAD_BUDGET: u64 = 330;

/// 控制面前缀常量（**客户端侧的唯一真源**：定义点唯一在 `crate::schema::tuning`）。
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

/// 默认租约期限（毫秒）：取得锁时的默认期限。
pub const DEFAULT_TTL_MS: u64 = 60_000;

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
/// 与 `crate::engine::schedule::JUDGE_STEPS`（L2 的同名常量）与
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

/// 缓存版本号（落盘版本面；键派生式在 L1 `crate::schema::cache`）。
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

/// 层号探测下界（`crate::engine::space::Space` 无层枚举读口，见模块头注「层枚举缺口」）。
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

/// 知识压缩的字符预算：**全仓唯一定义处**，不读环境变量。
pub const KB_CHAR_BUDGET: usize = 2000;

// ============================================================================
// ============================================================================

/// 判定重试总次数（含首次）。
pub const ATTEMPTS: u32 = 3;

/// 请求侧采样温度。
pub const NARRATIVE_AGENT_PERSONA_TEMPERATURE: f64 = 0.2;

/// 请求侧采样温度。
pub const NARRATIVE_AGENT_PERSONALITY_EVOLUTION_TEMPERATURE: f64 = 0.2;

/// 请求侧采样温度。
pub const NARRATIVE_AGENT_PSYCHE_CONF_TEMPERATURE: f64 = 0.2;

// ============================================================================
// ============================================================================

/// 小数位常量：写入路径按 `ND` 位取整（§8.5「小数位 `const ND: u32 = 10`」）。
///
/// `const` 无地址，不受 §4.0「模块级只读登记表」约束。
pub const ND: u32 = 10;

/// 生成即泄压的固定幅度：越阈生成目标后，对应供给量抬升这一数量。
pub const RELIEF: f32 = 0.1;

/// 优先级默认值：`NaN` 归此值（越界的强度会让排序键失去单源），也是 `repair_state` 的钳制口。
pub const PRIORITY_DEFAULT: f32 = 0.5;

/// 常态基线推导的采样温度（`world.baseline` 位点）。
pub const NARRATIVE_SIM_WORLDMODEL_TEMPERATURE: f64 = 0.0;

/// 滞后停滞的下限（连续无进展回合数达到它才算「停滞」）。
///
/// 单源阈值（参照实现 `storygen/sim/planning.py:211-217` 的 `stall_limit=3`）。
pub const STALL_LIMIT: u8 = 3;

/// 防抖下限（换过计划后的最短观察回合数）。
///
/// 单源阈值（参照实现 `storygen/sim/planning.py:211-217` 的 `debounce=2`）。
pub const DEBOUNCE: u32 = 2;

// `NOON_HOUR`（原值 12.0）**不在本件**：它是 `HOURS_PER_DAY / 2.0` 这种**公式派生值**。
// 不放类型 / 函数 / 派生式」——派生式豁免、留在消费模块。
// 定义点：`mind::sim::worldmodel`（该模块是该值的唯一消费方）。

/// 无气候事实时的中性温度档。
pub const NEUTRAL: f32 = 0.5;

/// 天光曲线的白昼起时（`6.0` 时前天光为零）。
pub const NARRATIVE_SIM_WORLDMODEL_DAY_START_HOUR: f64 = 6.0;

/// 天光曲线的白昼止时（`18.0` 时后天光为零）。
pub const NARRATIVE_SIM_WORLDMODEL_DAY_END_HOUR: f64 = 18.0;

// `NARRATIVE_SIM_WORLDMODEL_DAY_HALF_SPAN`**不在本件**：它是
// `02-crate与目标文件.md:498`「本件只放 `const`，不放派生式」豁免、留在消费模块。
// 定义点：`mind::sim::worldmodel`（该模块是该值的唯一消费方）。

/// 态度注记折算幅度时的十位刻度（长度取模到十位，幅度按十分之一计）。
pub const NARRATIVE_SIM_DRIVES_MAG_SCALE: u16 = 10;

/// 计划进展净值每拍的增减步长。
pub const NARRATIVE_SIM_PLANNING_PROG_STEP: f32 = 1.0;

// ============================================================================
// ============================================================================

/// clap 用法错误的退出码（64 / `EX_USAGE`）。**不进** `Exit` 闭集：2 是配置错误的语义位，
/// 用法错误必须可与之判别（§1.3「命令面」行 `02:403`）。
pub const USAGE_CODE: i32 = 64;

/// 健康探针的采样间隔（秒）。探针节奏常量的唯一定义点（`10:307`；§6.3 与 §11.7.14 只按名引用）。
pub const HEALTH_PROBE_INTERVAL_S: u64 = 30;

/// 连续失败多少次算不健康（`10:308`）。
pub const HEALTH_FAIL_STREAK: u8 = 3;

/// 显存采样间隔（秒）：`app::wiring::spawn_vram_probe` 按此间隔调一次 `vram(None)`。
///
/// 值 60 的断言在 `rewrite/crates/app/tests/shutdown.rs:203`。
pub const VRAM_PROBE_INTERVAL_S: u64 = 60;
