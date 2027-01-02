# 项目拆分：模组与模块

日期：2027-01-01 晚。配合 [`GOLDEN_RULES.md`](GOLDEN_RULES.md) 和 [`AGENTS.md`](AGENTS.md) 使用。

以后每天只攻一个**模块**。每个模块先开分支，做完再合并回 `main`。一天做不完，第二天继续同一模块，不开下一个。

观察者和本地 LLM 推演一起搁置，不再推进。当前主线是 **黑暗奇幻 · 类魂 · 废土末日 · 科技 · ARPG · 日系游戏 · 日系剧情** 的步行游戏（用户 2027-01-01 明确）：设定为高科技文明在末日之后的黑暗奇幻世界，旧文档的“赛博朋克都市废土”仅指城市街区的表层景观；美术追求精致高模、真实建筑、机械生物、怪兽、龙。

---

## 分支规矩

- 主干：`main`
- 模块分支：`mod/<编号>-<短名>`，例如 `mod/d3-rpg-loop`
- 从最新 `main` 拉出
- 只改该模块名下的文件
- 完成定义达到后合并回 `main`
- 用户要求上传时再推送
- 不在模块分支上顺手做下一个模块

---

## 模组 A — 世界模拟

真源：`crates/`、`worlds/`、`runs/`、`configs/`。

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| A1 | 内核与契约 | `crates/kernel` | 已站住 | `cargo test -p kernel` 通过 |
| A2 | 世界回合 | `crates/world` | 已站住；离线角色不走路是已知现象 | 不改判定闭集也能 `inspect` 对照局 |
| A3 | 心智 | `crates/mind` | 已站住 | 测试通过 |
| A4 | 推理传输 | `crates/llm` | 搁置，和观察者一起不推进 | 本阶段不拉起服务 |
| A5 | 应用命令 | `crates/app` | 搁置，导演 inject / rewind 随观察者冻结 | 不推进 |
| A6 | 废土世界包 | `worlds/wasteland` | 8 地点 8 人 | `validate` 通过 |
| A7 | 奇幻世界包 | `worlds/darkfantasy` | 8 地点 8 人 | `validate` 通过 |
| A8 | 离线对照局 | `runs/wasteland_50`、`runs/darkfantasy_50` | 搁置，随观察者冻结 | 不重跑，除非用户要求 |
| A9 | `--at-hour` 语义 | `crates/app` CLI 与写入 | 搁置，随观察者冻结 | 不推进 |

---

## 模组 B — 引擎与工具链

真源：仓库外 `C:\World\bones-games-engine`，本仓库只记环境。

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| B1 | Windows 编译环境 | `docs/BONES_WINDOWS_TOOLCHAIN.md` | Bones 0.11.0 git 检出，Blood 0.0.30（2027-01-02 由 0.0.28 升级），MSYS2 Clang 23.1.8 | `blood build` 能出 exe；引擎更新走 `git pull` |
| B2 | 官方 LLVM 替换 | 同上 | 等待官方 x64 包 | 验证 `starter.exe` 与游戏 exe 后再换 |
| B3 | 原生验收链 | 构建脚本与 PLAY | 已用 exe + 截图 | 用 Windows exe 的截图或日志验收 |

Bones 引擎本身不进本仓库。改引擎要另开任务，不和游戏模块混做。

---

## 模组 C — 观察者入口（搁置）

程序：`theword_view.exe`。源码：`view/*.blood`、`view/load.blood`。

观察者和本地 LLM 推演一起搁置。本模组不再排进每日任务。已有程序、圆环图、HUD 留在盘上，当作实验结果。用户重新点名之前，不开 C 的分支。

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| C1 | 只读加载 | `view/load.blood` | 搁置 | 不推进 |
| C2 | 观察者 HUD | `view/theword_view.blood`、`view/assets/ui` | 搁置 | 不推进 |
| C3 | 观察者场景 | `view/assets/world_wasteland.scene`、`world_darkfantasy.scene` | 搁置，仍是 36 m 圆环 | 不推进 |
| C4 | 观察者声音 | `view/assets/sounds` | 搁置 | 不推进 |
| C5 | 观察者交付包 | 以后包装 | 搁置 | 不推进 |

---

## 模组 D — 魂类步行入口

程序：`theword_walk.exe`。源码：`view/walk/`。这是当前主线。

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| D1 | 手柄与键鼠 | `view/walk/theword_walk.blood` 绑定与 HUD | 分键日志已写；开窗读到 Xbox 360 Controller；实按仍待确认 | 开窗后左杆、右杆、A/B/X/Y/LB/RB/Back 各有日志或玩家确认 |
| D2 | 第三人称走路镜头 | 同上，相机与 `keep_shot` | 贴楼时镜头侧向让开；塔楼南面与诊所墙新截图角色可读，墙未占满画面 | 灰港到车站一路角色不出画 |
| D3 | 战斗 | 锁定、攻击、受击、死亡、动作阶段、弹反、Boss | 轻重挥砍分 buildup / strike / recover。弹反有完美、普通、早按失败、按住普通格挡。狼人 Boss 三招 `slash`/`heavy`/`sweep`，半血第二阶段。地下迷宫能走到 `y=-5.9848`；迷宫专属怪 VampireBat / SwampLimule / Gargoyle。阶段 6.2：11 个 `.sfx` 全部接线。阶段 7：新武器 Short Sword / Claymore（键 5 切换）、商人 NPC（卖短剑/克莱莫/药瓶） | 三处都能锁定并打倒；动作阶段有日志；弹反成功和失败都有证据 |
| D4 | RPG 循环 | 耐力、魂、药瓶、篝火、掉魂、升级、跳跃、背包、装备栏 | 无窗已跑通花耐力、喝药、休息、掉魂捡魂、升级、跳跃、落地反馈/硬直、跳砍（阶段 5：`walk: land` / `walk: jump attack`）。开局 HUD `装备 右手 Heavy Sword 左手 无盾`。按 5 后左手 Kite Shield。按 4 后空手。喝药仍把药瓶扣到 2。开窗实按仍待确认 | 开窗能花耐力、喝药、休息、捡魂、升级、跳跃、装备和卸下 |
| D5 | 角色与武器外观 | `view/assets/souls-cast`、adopt 与握持 | 玩家已换成 Rocketbox male adult 02，1.82 m，右手 Heavy Sword；侧视能认出剑面和护手。敌人仍是 Punk / Witch / Soldier 与斧 | 截图能认出人和剑 |
| D6 | 步行同步与编译 | `view/walk` → `games/theword_walk` | `view/walk/sync-to-engine.ps1` 一键同步（robocopy /E + 资产根 `*.mat` + `sounds`；`-Build` 跑 `blood check` + release build；`-Verify -Frames N` 无窗冒烟）；`view/walk/build-verify.ps1`（同步+check+build+冒烟+日志断言）；`view/walk/package-win.ps1`（Windows 打包，输出 `build/release/TheWord/` 与 `TheWord-windows-x64.zip`）。exe 时间戳 **2027-01-02 13:54:41**（阶段 7 构建，27,680,256 字节） | 一键脚本能重编出新 exe |

地下迷宫入口在诊所东侧 `(28, 56)`。**阶段 3 已接上通用交互系统（G / 十字键下）、迷宫 2 敌（可锁定/打倒/掉魂）、4 个箱子（可开，给魂/药瓶/装备）与篝火复位联动**；出洞后 y 回正，地下 HUD 读「地下诊所」。**阶段 6.1/6.3 已加**：标题（开始/继续/重开/退出/设置）、暂停菜单、设置页（音量/键位/画质）、死亡结算页 + Enter/PAD_A 确认在最后篝火重生、掉魂/捡魂/再死丢失规则、`logic.save/load` 存档（`walk` 与 `walk_settings` 槽，版本 1，篝火休息即存档、启动可继续）。**阶段 5**：落地反馈与大落地短硬直（`walk: land` / `walk: land heavy`）、空中跳砍（`walk: jump attack`）、握持复核停手。**阶段 6.2**：11 个 `.sfx` 全部接线（事件音、区域循环、战斗音）。跳跃落地已实测触发（`walk: jump land`，阶段 1）。D1 和 D4 还要玩家开窗实按确认。

---

## 模组 E — 城市地图

步行地图：`view/assets/world_wasteland_city.scene`。

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| E1 | 城市尺度与路网 | 场景地形、主路、出生点 | 约 420 m，灰港出生 | 开窗出生 HUD 读灰港 |
| E2 | 车站广场 | 车站地标与碰撞 | 旧卡点已打开 | 能走到车站 HUD，镜头不丢 |
| E3 | 其余地标可达 | 商场、诊所、数据塔、净水站、黑市、农场、桥 | 八个地标都已走到 HUD | 八个地标都能走到 HUD |
| E4 | 街区辨识 | 六街区剪影 | 灰港、车站、工业、封锁桥、商场广告牌、农场水塔不看 HUD 也能认 | 不看 HUD 也能认出至少四个街区 |
| E5 | 废墟替换 | `view/assets/city`、FBX 废墟 | **阶段 2 完成**：主路/横路/交叉口/桥全部换成程序化路面模型 `city/road_{pave,cross,bridge,cone}.txt`，街具与车辆换成 `city/hires` / `city/cyber` / `city/postapo` / `city/clutter` / `city/vehicles`；场景内 `kenney/` 与 `city/kenney/` 引用为 0；38 个未引用 Kenney 文件已删（2,742,309 字节）。scene check 0 errors / 12 warnings（全 overlap） | 主路和街具先换成高精度或引擎件，再删仍被引用的 Kenney 文件 |
| E6 | 室内 | 场景 `building` 与步行进门验收 | **阶段 4 完成**：15 栋 Bones `building` 可进；场景末尾新增 5 个 `indoor_*` 交互点位（`indoor_haven_fire`、`indoor_haven_pickup`、`indoor_station_fire`、`indoor_road48_fire`、`indoor_smith_fire`），步行代码用 `g.level.find()` 接入交互系统（G / 十字键下）：室内篝火休息（4 栋：灰港旅馆、中站旅馆、48 号路旅馆、铁匠铺）+ 灰港旅馆拾取药瓶。证据 `build\theword_walk_stage4*.png/.log` | 至少一处可跨进门洞，并有室内截图 |

E 模块改场景后，必须重编 D 的 exe 再截图。场景和步行是两个模块，但验收要一起看。

---

## 模组 F — 资产库

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| F1 | 环境包入库 | `hires-env`、`hires-urban` | 淘汰的 Kenney 低模 staging 包、低模角色 `packs/characters` 和下载 zip 已删。`hires-urban` 与 `hires-env` 保留 | 现行 MANIFEST 与磁盘一致 |
| F2 | 场景子集与内嵌贴图 | `view/assets/city`、`kenney` | `city/hires` 有 66 个 GLB，场景大量引用；阶段 2 后主城场景对 `city/kenney` 与 `kenney/` 引用为 0（`city/kenney` 25 个 GLB 已删）。`pbr_textured_building` 只入库未摆。冻结的 `world_wasteland.scene` / `world_darkfantasy.scene` 仍引用 `kenney/`（冻结线未动） | 当前主线引用缺失 0；引用的 GLB 无外部贴图 uri，且只用 `TEXCOORD_0` |
| F3 | 角色武器库 | `view/assets/packs/souls-cast`、`view/assets/souls-cast`、`hires-cast` | 游戏目录已有 Rocketbox male 01/02、female 02 和 `HeavySword.glb`。步行玩家已换 male 02 与 Heavy Sword。军事 FBX 路径未修；Axe 仍只有 blend | 游戏目录有对应文件 |
| F4 | 许可与署名 | 各包 `License.txt`、`SOURCE.txt`、`MODELS.csv`、清理报告 | 保留包的许可仍在；已删低模的许可和来源记在清理报告 | 进游戏的包都能指出许可；淘汰包的清理有记录 |
| F5 | 下载缓存 | `_dl`、`_zips`、`_tex_fetch` | `env-kits/_tex_fetch` 与 `urban-extra/_zips` 已删。hires 包自己的下载缓存保留未跟踪 | 不入库，且不和淘汰低模混在一起 |

---

## 模组 G — 文档与交接

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| G1 | 项目规则与开工引导 | `docs/GOLDEN_RULES.md` | 已写入 Bones 技能加速路径、动作时间窗、资产删除、可进屋建筑和地下空间、总结时段规则 | 每条规则以后仍必要，且与当天主线一致 |
| G2 | 模块表 | `docs/MODULES.md` | 本文件 | 每天开工先改这里的现状 |
| G7 | 子代理名册 | `docs/AGENTS.md` | 已按旧任务分类 | 每次派工只从名册挑选 |
| G3 | 玩法说明 | `docs/settings/PLAY.txt` | 阶段 0 已改到当前 exe 20:41:24；挥砍阶段、弹反、狼人、可进屋建筑和地下入口与程序一致 | 启动命令和键位与当前程序一致 |
| G4 | 大地图计划 | `docs/settings/LARGE_MAP.md` | 有 | 坐标与场景一致 |
| G5 | 总计划 | `docs/settings/PLAN.md` | 阶段 0 已同步到 2027-01-01 磁盘（main @ `b1f16ec`、exe 20:41:24）；顺序指针改到已批准执行计划 `docs/reports/20270101/EXECUTION-PLAN-APPROVED.md`，观察者与 LLM 继续搁置 | 与当天主线一致 |
| G6 | 旧分路回顾 | `docs/reports/` | 只作档案 | 不再当开工依据 |

---

## 当前建议的每日顺序

主线是魂类步行。阶段顺序以已批准执行计划 [`docs/reports/20270101/EXECUTION-PLAN-APPROVED.md`](reports/20270101/EXECUTION-PLAN-APPROVED.md) 第 2 节为准；**细计划以 docs/reports/20270101/EXECUTION-PLAN-APPROVED.md 为准（旧 settings/NEXT.md 已标注以路线图为准）**。

已批准阶段顺序（2027-01-01 用户确认；每阶段完成定义达到并验收通过后才进下一阶段）：

1. 阶段 0 文档收口（本次，`mod/0-docs-sync`；改动待主会话验收提交）
2. 阶段 1 脚本回归 + 清 decal/悬空警告
3. 阶段 3 交互系统 + 迷宫敌人箱子
4. 阶段 6.1 外壳/死亡重生
5. 阶段 6.3 存档
6. 阶段 2 城市换装（E5）
7. 阶段 4 室内
8. 阶段 5 落地/跳砍/握持
9. 阶段 6.2 音频
10. 阶段 7 内容与打包

观察者模组 C、推理 A4、导演命令 A5、对照局 A8 保持冻结。每做完一项，按该模块的文件边界和完成定义收口，再开下一项。
