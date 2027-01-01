# 未完成项统筹

日期：2027-01-01 晚（阶段 0 文档收口，核对时刻 2027-01-01 21:35）。对照磁盘重排。观察者和本地 LLM 推演一起搁置，不再推进。不提交 git，除非用户另外要求。

以后开工先读 [`GOLDEN_RULES.md`](../GOLDEN_RULES.md)、[`MODULES.md`](../MODULES.md)、[`AGENTS.md`](../AGENTS.md)。后续顺序以已批准执行计划 [`EXECUTION-PLAN-APPROVED.md`](../reports/20270101/EXECUTION-PLAN-APPROVED.md) 为准（[`NEXT.md`](NEXT.md) 已标注以 2027-01-01 路线图为准）。本文件只留当前缺口。

## 已经站住的

- 主干：`main` @ `b1f16ec`（2027-01-01 21:32:51 +0800；核对时刻 21:35）。历史已本地瘦身为单一根提交 `8c6d342`；本地 `main` 暂无 upstream 跟踪；瘦身后与远端无共同祖先（普通 `git push` 会被拒，推送要用户确认后 `--force-with-lease`；`backup/assets-ab1964a` 永不推送）。旧全历史备份在 `C:\World\theword-full-history-20270101.bundle`。阶段 0 文档收口改动在 `mod/0-docs-sync` 分支，待验收提交。
- 步行：`theword_walk.exe` 时间戳 **2027-01-01 20:41:24**（27,463,168 字节；`view/walk/sync-to-engine.ps1 -Build` 一键同步 + 编译）。加载 `world_wasteland_city`，灰港出生。玩家是 Rocketbox male adult 02，1.82 m。开局右手 Heavy Sword，左手无盾，Kite Shield 在背包。
- 动作：轻击/重击分 buildup / strike / recover。弹反有完美、普通、早按失败、按住普通格挡。灰港西南狼人两招三阶段，半血进第二阶段。
- 城市：745 entity，15 栋 Bones `building`。灰港 `haven_inn_e1` 已走到室内。出生点 `start at=0,0.26,92`，`bones scene check` 不再报 `spawn-blocked`。
- 地下：诊所东侧 `(28, 56)` 入口。6 室下水道迷宫能下到 `y=-5.9848`。迷宫图能看见砖墙、天花板和角色。
- 资产：`city/hires` 66 个 GLB，场景引用 177 处。淘汰低模和 staging 包已删，合计 **690,894,684 字节**。步行城 183 个唯一模型路径缺失 0，`bones scene check` 为 `0 errors, 29 warnings, 2 notes`。
- 文档（2027-01-01 阶段 0 收口）：`MODULES.md`、`settings/{NEXT,CONTINUE,PLAN,PLAY}` 的 exe 时间已统一到 **2027-01-01 20:41:24**，提交事实改到当前 `main` @ `b1f16ec`（瘦身根提交 `8c6d342`）；旧的 `mod/*` 分支尖端提交不再写进这些文件。

## 仍开放

1. 主路仍是 Kenney `city-kit-roads`。`city/kenney` 还剩 25 个被场景引用的 GLB。要先换路面和街具，再删文件。
2. 地下迷宫配方写了 2 foes、4 chests。还没有刷成可锁定、可打倒的步行敌人，也没有可开箱子。
3. 15 栋楼已能进门。灰港旅馆的室内交互、篝火、拾取还没接。
4. 跳跃能离地，最高约 1.06 m。落地反馈 `Hero.landing()`、跳砍、握持仍未做。
5. 手柄能读到 Xbox 360 Controller。开窗实按和整圈 RPG 闭环仍要玩家确认。
6. 冻结观察者 `world_wasteland.scene` 仍指向已删的 commercial 楼。观察者若再加载，会有缺模。这个文件这轮不改。

## 本轮不做

- 观察者与本地 LLM 推演保持冻结。
- 法术、多人以后再开模块。
- `pbr_textured_building` 不按原尺摆进城。

## 文件分工

- 城市场景、可进屋建筑、路面：`view/assets/world_wasteland_city.scene` 与 `view/assets/city/`
- 步行战斗、动作、地下迷宫：`view/walk/theword_walk.blood`
- 规则与总结：`docs/GOLDEN_RULES.md`、`docs/reports/20270101/`
- 两边都要同步到 `C:\World\bones-games-engine\games\theword_walk\`
