# 项目拆分：模组与模块

日期：2026-12-31。配合 [`GOLDEN_RULES.md`](GOLDEN_RULES.md) 和 [`AGENTS.md`](AGENTS.md) 使用。

以后每天只攻一个**模块**。每个模块先开分支，做完再合并回 `main`。一天做不完，第二天继续同一模块，不开下一个。

观察者和本地 LLM 推演一起搁置，不再推进。当前主线是赛博朋克都市废土上的魂类步行。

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
| B1 | Windows 编译环境 | `docs/BONES_WINDOWS_TOOLCHAIN.md` | MSYS2 Clang 23.1.8 | `blood build` 能出 exe |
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
| D3 | 战斗 | 锁定、攻击、受击、死亡 | 灰港 Punk、车站 Witch、黑市巷 Soldier 三处都已锁定并打倒 | 三处都能锁定并打倒 |
| D4 | RPG 循环 | 耐力、魂、药瓶、篝火、掉魂、升级 | 手柄升级已绑；无窗脚本已跑通花耐力、喝药、休息、掉魂捡魂、升级；开窗实按仍待确认 | 开窗能花耐力、喝药、休息、捡魂、升级 |
| D5 | 角色与武器外观 | `view/assets/souls-cast`、adopt 与握持 | 背视、侧视、四分之三能认出 Adventurer、Punk 和大剑；Witch 与 Soldier 侧视能认出斧 | 截图能认出人和剑 |
| D6 | 步行同步与编译 | `view/walk` → `games/theword_walk` | 手工同步 | README 命令能重编出新 exe |

名单上的 D1、D4、D2、D3、E3、E4、E5、D5 已推进。E6 室内仍标以后。D1 和 D4 还要玩家开窗实按确认。`city/hires` 已有 28 个嵌贴图 GLB 并写进 live 场景。当前角色武器仍未替换。

---

## 模组 E — 城市地图

步行地图：`view/assets/world_wasteland_city.scene`。

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| E1 | 城市尺度与路网 | 场景地形、主路、出生点 | 约 420 m，灰港出生 | 开窗出生 HUD 读灰港 |
| E2 | 车站广场 | 车站地标与碰撞 | 旧卡点已打开 | 能走到车站 HUD，镜头不丢 |
| E3 | 其余地标可达 | 商场、诊所、数据塔、净水站、黑市、农场、桥 | 八个地标都已走到 HUD | 八个地标都能走到 HUD |
| E4 | 街区辨识 | 六街区剪影 | 灰港、车站、工业、封锁桥、商场广告牌、农场水塔不看 HUD 也能认 | 不看 HUD 也能认出至少四个街区 |
| E5 | 废墟替换 | `view/assets/city`、FBX 废墟 | 主路废墟已错开；远郊已摆 hires 公寓/厂房立面，出生街有高精度路灯和路障 | 主路两侧不再是同一栋楼重复 |
| E6 | 室内 | 以后 | 未做 | 至少一处可进门 |

E 模块改场景后，必须重编 D 的 exe 再截图。场景和步行是两个模块，但验收要一起看。

---

## 模组 F — 资产库

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| F1 | 环境包入库 | `view/assets/packs/city-wasteland`、`urban-extra`、`env-kits`、`hires-env`、`hires-urban` | `hires-urban` 64 个嵌贴图 GLB 已验收；`hires-env/packed` 有 36 个自包含 GLB；工业包仍是 BLEND | MANIFEST 与磁盘一致 |
| F2 | 场景子集与内嵌贴图 | `view/assets/city`、`kenney` | `city/hires` 已有 28 个嵌贴图 2K GLB，live 场景已引用 | 引用的 GLB 无外部贴图 uri |
| F3 | 角色武器库 | `view/assets/packs/souls-cast`、`view/assets/souls-cast`、`hires-cast` | 游戏仍用 Adventurer / Claymore / Axe。Rocketbox 贴图已绑上，Heavy Sword 已打成 GLB | 游戏目录有对应文件 |
| F4 | 许可与署名 | 各包 `License.txt`、`SOURCE.txt`、`MODELS.csv` | 大部分已留 | 进游戏的包都能指出许可 |
| F5 | 下载缓存 | `_dl`、`_zips`、`_tex_fetch` | 不入库 | 保持未跟踪 |

---

## 模组 G — 文档与交接

| 编号 | 模块 | 文件边界 | 现状 | 完成定义 |
| --- | --- | --- | --- | --- |
| G1 | 项目规则与开工引导 | `docs/GOLDEN_RULES.md` | 已收成跨模块规则 | 每条规则以后仍必要，且与当天主线一致 |
| G2 | 模块表 | `docs/MODULES.md` | 本文件 | 每天开工先改这里的现状 |
| G7 | 子代理名册 | `docs/AGENTS.md` | 已按旧任务分类 | 每次派工只从名册挑选 |
| G3 | 玩法说明 | `docs/settings/PLAY.txt` | 需跟 exe 同步 | 启动命令和键位与当前程序一致 |
| G4 | 大地图计划 | `docs/settings/LARGE_MAP.md` | 有 | 坐标与场景一致 |
| G5 | 总计划 | `docs/settings/PLAN.md` | 已改成观察者与 LLM 一起搁置 | 与当天主线一致 |
| G6 | 旧分路回顾 | `docs/reports/` | 只作档案 | 不再当开工依据 |

---

## 当前建议的每日顺序

主线是魂类步行。建议：

1. D1 手柄收尾，小任务
2. D4 RPG 循环补完与开窗验收
3. D2 贴楼镜头
4. E3 八地标可达
5. E4 / E5 街区辨识与废墟
6. D5 外观再收

观察者模组 C、推理 A4、导演命令 A5、对照局 A8 保持冻结。用户已授权按这份名单自己往下推进，不必再点名。每做完一项，按该模块的文件边界和完成定义收口，再开下一项。
