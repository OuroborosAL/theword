# 未完成项统筹

日期：2027-01-01 晚。对照磁盘重排。观察者和本地 LLM 推演一起搁置，不再推进。不提交 git，除非用户另外要求。

以后开工先读 [`GOLDEN_RULES.md`](../GOLDEN_RULES.md)、[`MODULES.md`](../MODULES.md)、[`AGENTS.md`](../AGENTS.md)。后续顺序看 [`NEXT.md`](NEXT.md)。本文件只留当前缺口。

## 已经站住的

- 主干：`main`，已快进到 `4196f04`。本地比 `origin/main` 超前 2 个提交。低模删除和这批文档尚未提交。
- 步行：`theword_walk.exe` 时间戳 **2027-01-01 03:17:24**。加载 `world_wasteland_city`，灰港出生。玩家是 Rocketbox male adult 02，1.82 m。开局右手 Heavy Sword，左手无盾，Kite Shield 在背包。
- 动作：轻击/重击分 buildup / strike / recover。弹反有完美、普通、早按失败、按住普通格挡。灰港西南狼人两招三阶段，半血进第二阶段。
- 城市：745 entity，15 栋 Bones `building`。灰港 `haven_inn_e1` 已走到室内。出生点 `start at=0,0.26,92`，`bones scene check` 不再报 `spawn-blocked`。
- 地下：诊所东侧 `(28, 56)` 入口。6 室下水道迷宫能下到 `y=-5.9848`。迷宫图能看见砖墙、天花板和角色。
- 资产：`city/hires` 66 个 GLB，场景引用 177 处。淘汰低模和 staging 包已删，合计 **690,894,684 字节**。步行城 183 个唯一模型路径缺失 0，`bones scene check` 为 `0 errors, 29 warnings, 2 notes`。

## 仍开放

1. 主路仍是 Kenney `city-kit-roads`。`city/kenney` 还剩 25 个被场景引用的 GLB。要先换路面和街具，再删文件。
2. 地下迷宫配方写了 2 foes、4 chests。还没有刷成可锁定、可打倒的步行敌人，也没有可开箱子。
3. 15 栋楼已能进门。灰港旅馆的室内交互、篝火、拾取还没接。
4. 跳跃能离地，最高约 1.06 m。落地反馈 `Hero.landing()`、跳砍、握持仍未做。
5. 手柄能读到 Xbox 360 Controller。开窗实按和整圈 RPG 闭环仍要玩家确认。
6. 冻结观察者 `world_wasteland.scene` 仍指向已删的 commercial 楼。观察者若再加载，会有缺模。这个文件这轮不改。
7. `PLAN.md`、`PLAY.txt` 仍有旧 exe 时间和旧状态，要按当前磁盘再改。

## 本轮不做

- 观察者与本地 LLM 推演保持冻结。
- 法术、多人以后再开模块。
- `pbr_textured_building` 不按原尺摆进城。

## 文件分工

- 城市场景、可进屋建筑、路面：`view/assets/world_wasteland_city.scene` 与 `view/assets/city/`
- 步行战斗、动作、地下迷宫：`view/walk/theword_walk.blood`
- 规则与总结：`docs/GOLDEN_RULES.md`、`docs/reports/20270101/`
- 两边都要同步到 `C:\World\bones-games-engine\games\theword_walk\`
