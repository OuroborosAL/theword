# 导演切片试玩记录

**搁置。** 观察者和本地 LLM 推演一起搁置，不再推进。本文件只作档案。

日期：2026-12-30。Windows 本地。未改 `crates/` 与 `view/`。未提交 git。未拉起推理服务。

对照局 `runs/wasteland_50` 与 `runs/darkfantasy_50` 只复制、不改写。导演动作只打在副本上。

检查点目录按 `run_dir` 路径哈希落在仓库根，复制运行目录后必须另拷一份快照，否则 `inject` / `resume` / `rewind` 找不到 50 回合检查点：

- `wasteland_50_7f3c7bc8f1f6c22d_snapshot` → `wasteland_50_dir_9bf7137b5a480e4d_snapshot`
- `darkfantasy_50_c0d41de5e83effda_snapshot` → `darkfantasy_50_dir_bfdd2cce783d7d9e_snapshot`

命令均在 `C:\World\theword-git` 执行，二进制为 `target\debug\app.exe`。画面从 `C:\World\bones-games-engine` 启动现有 `build\theword_view.exe`，`THEWORD_RUN` 指向导演副本。

---

## 废土 `runs/wasteland_50_dir`

### 复制

```powershell
Copy-Item .\runs\wasteland_50 .\runs\wasteland_50_dir -Recurse
Copy-Item .\runs\wasteland_50_cfg .\runs\wasteland_50_dir_cfg -Recurse
Copy-Item .\wasteland_50_7f3c7bc8f1f6c22d_snapshot .\wasteland_50_dir_9bf7137b5a480e4d_snapshot -Recurse
```

### 1. 注入前 inspect

```powershell
.\target\debug\app.exe inspect --run-dir C:\World\theword-git\runs\wasteland_50_dir --format text
```

- 时钟：turn=50 day=6 hour=14.0
- 角色：8
- 事件：829/829
- 最后一条非账本事件：`T50 #816 [act] 梁朔 @ 封锁桥: 寻求补给: 觅食与进食`

### 2. 即时 inject

导演句取 `worlds/wasteland/inject.txt` 第一行。

```powershell
.\target\debug\app.exe inject --run-dir C:\World\theword-git\runs\wasteland_50_dir --config-dir C:\World\theword-git\runs\wasteland_50_dir_cfg --text "净水站的主泵突然停转，净水短暂停供，排队的人群开始骚动。"
```

结果：`inject ok: eid=830 turn=50`

inspect 末行：

```text
  T50 #830 [act] world @ -: 净水站的主泵突然停转，净水短暂停供，排队的人群开始骚动。
```

### 3. 注入后截图

```powershell
cd C:\World\bones-games-engine
$env:BONES_HEADLESS = 1
$env:BONES_FRAMES = 60
$env:BONES_SHOT = "C:\World\bones-games-engine\build\theword_view_wasteland_inject.png"
$env:THEWORD_RUN = "C:\World\theword-git\runs\wasteland_50_dir"
.\build\theword_view.exe
```

截图：`C:\World\bones-games-engine\build\theword_view_wasteland_inject.png`

画面 HUD 仍写 `回合 50 · 事件 829`，底部仍是 `816 行动 封锁桥 / 寻求补给: 觅食与进食`。导演句没有出现在窗口里。原因：观察者优先读 `material_pack.json`，而 `inject` 只追加 `events.jsonl`，没有重导出素材包。

### 4. 定时 inject + resume

当前钟 hour=14.0，选用仍在前方的 `--at-hour 18`。未传 `--at-day`，CLI 用当前日 day=6。

```powershell
.\target\debug\app.exe inject --run-dir C:\World\theword-git\runs\wasteland_50_dir --config-dir C:\World\theword-git\runs\wasteland_50_dir_cfg --text "沙尘暴的前锋压过屋顶农场，水培棚的薄膜被撕开一道长口。" --at-hour 18
.\target\debug\app.exe resume --run-dir C:\World\theword-git\runs\wasteland_50_dir --config-dir C:\World\theword-git\runs\wasteland_50_dir_cfg --turns 3 --offline
```

- 定时 inject：`inject ok: eid=831 turn=50`
- 事件立刻落盘，时刻仍是 `when.turn=50 hour=14.0`，不是 18 时才出现
- resume 成功，时钟到 turn=53 day=6 hour=23.0
- resume 三回合行动句仍是「寻求补给: 觅食与进食」，没有第二条沙尘暴事件
- inspect / `events.jsonl` 里该导演句只出现一次，在 T50 #831

结论：`--at-hour` 被 CLI 接受并返回 ok，但事件在注入当下就进入时间线；resume 穿过 18 时后没有再次打出该句。

### 5. rewind 到 40

```powershell
.\target\debug\app.exe rewind --run-dir C:\World\theword-git\runs\wasteland_50_dir --config-dir C:\World\theword-git\runs\wasteland_50_dir_cfg --to-turn 40 --force
```

结果：`rewind ok: from_round=53 to_round=40 checkpoint=checkpoint-1-40.json backed_up=13`

inspect：

```text
=== worldsim inspect: C:\World\theword-git\runs\wasteland_50_dir ===
era=高科技都市废土  material_pack=true  events=689/689  corrupt_events=0  degrades=1  cost_rows=40
```

时钟：turn=40 day=5 hour=8.0。导演句已不在 `events.jsonl`。最后非账本事件：`T40 #675 [act] 寻求补给: 觅食与进食`。

截图：

```powershell
$env:BONES_SHOT = "C:\World\bones-games-engine\build\theword_view_wasteland_rewind.png"
$env:THEWORD_RUN = "C:\World\theword-git\runs\wasteland_50_dir"
.\build\theword_view.exe
```

路径：`C:\World\bones-games-engine\build\theword_view_wasteland_rewind.png`

画面仍显示 `回合 53 · 事件 870`。`rewind` 回滚了 `events.jsonl` / `state.json`，没有重写 `material_pack.json`（包内仍是 clock.turn=53、870 条事件）。

---

## 奇幻 `runs/darkfantasy_50_dir`

### 复制

```powershell
Copy-Item .\runs\darkfantasy_50 .\runs\darkfantasy_50_dir -Recurse
Copy-Item .\runs\darkfantasy_50_cfg .\runs\darkfantasy_50_dir_cfg -Recurse
Copy-Item .\darkfantasy_50_c0d41de5e83effda_snapshot .\darkfantasy_50_dir_bfdd2cce783d7d9e_snapshot -Recurse
```

### 1. 注入前 inspect

```powershell
.\target\debug\app.exe inspect --run-dir C:\World\theword-git\runs\darkfantasy_50_dir --format text
```

- 时钟：turn=50 day=6 hour=14.0
- 角色：8
- 事件：849/849
- 最后一条非账本事件：`T50 #835 [act] 沈无咎 @ 绞刑场: 寻求补给: 觅食与进食`

### 2. 即时 inject

导演句取 `worlds/darkfantasy/inject.txt` 第一行。

```powershell
.\target\debug\app.exe inject --run-dir C:\World\theword-git\runs\darkfantasy_50_dir --config-dir C:\World\theword-git\runs\darkfantasy_50_dir_cfg --text "夜禁钟响，城堡门落下铁闸，无印信者不得出入。"
```

结果：`inject ok: eid=850 turn=50`

inspect 末行：

```text
  T50 #850 [act] world @ -: 夜禁钟响，城堡门落下铁闸，无印信者不得出入。
```

### 3. 注入后截图

```powershell
$env:BONES_SHOT = "C:\World\bones-games-engine\build\theword_view_darkfantasy_inject.png"
$env:THEWORD_RUN = "C:\World\theword-git\runs\darkfantasy_50_dir"
.\build\theword_view.exe
```

截图：`C:\World\bones-games-engine\build\theword_view_darkfantasy_inject.png`

HUD 仍是 `回合 50 · 事件 849`，底部 `835 行动 绞刑场 / 寻求补给: 觅食与进食`。导演句未上屏。原因同废土：素材包未随 inject 更新。启动日志另有多条 Kenney `colormap.png` 未提供。

### 4. 定时 inject + resume

```powershell
.\target\debug\app.exe inject --run-dir C:\World\theword-git\runs\darkfantasy_50_dir --config-dir C:\World\theword-git\runs\darkfantasy_50_dir_cfg --text "礼拜堂拒收伤者，门前只许放下草药与圣水，不许抬人入内。" --at-hour 18
.\target\debug\app.exe resume --run-dir C:\World\theword-git\runs\darkfantasy_50_dir --config-dir C:\World\theword-git\runs\darkfantasy_50_dir_cfg --turns 3 --offline
```

- 定时 inject：`inject ok: eid=851 turn=50`
- 事件立刻落在 `when.turn=50 hour=14.0`
- resume 成功，时钟到 turn=53 day=6 hour=23.0
- 该导演句在时间线上只出现一次，resume 没有在 18 时再打出一次

### 5. rewind 到 40

```powershell
.\target\debug\app.exe rewind --run-dir C:\World\theword-git\runs\darkfantasy_50_dir --config-dir C:\World\theword-git\runs\darkfantasy_50_dir_cfg --to-turn 40 --force
```

结果：`rewind ok: from_round=53 to_round=40 checkpoint=checkpoint-1-40.json backed_up=13`

inspect：`events=699/699`，`cost_rows=40`。时钟 turn=40 day=5 hour=8.0。最后非账本事件：`T40 #684 [act] 寻求补给: 觅食与进食`。

截图：`C:\World\bones-games-engine\build\theword_view_darkfantasy_rewind.png`

画面仍显示 `回合 53 · 事件 896`。素材包未随 rewind 回退（包内 clock.turn=53、896 条事件）。

---

## 对照局复查

```powershell
.\target\debug\app.exe inspect --run-dir C:\World\theword-git\runs\wasteland_50 --format text
.\target\debug\app.exe inspect --run-dir C:\World\theword-git\runs\darkfantasy_50 --format text
```

| 对照局 | 时钟 | 事件 | 导演句 |
|---|---|---|---|
| `runs/wasteland_50` | turn=50 day=6 hour=14.0 | 829 | 无 |
| `runs/darkfantasy_50` | turn=50 day=6 hour=14.0 | 849 | 无 |

`state.json` / `events.jsonl` 的 SHA256 与切片开始前一致：

- wasteland state `10C4B52EA950A5052D06F0D693EA47BBD201DDE74D0A7F4139D4EF57E45B1EE8`
- wasteland events `5501A29B0EB81A9D925BE5A50B480A80432EAFEDB37240CA1A576AAB1837A2ED`
- darkfantasy state `A986D4550AD30581D9D8F6332D8765C1DFBAA813D64045C356876F43DAC9F4B7`
- darkfantasy events `F2FED8321F4085FA77153F1FC82ACC1BE29EBAFF73347EB9A0C2FEF32589B648`

---

## 完成情况

| 步骤 | 废土 | 奇幻 |
|---|---|---|
| 即时 inject，inspect 见到导演句 | 完成 | 完成 |
| 定时 inject + resume --offline --turns 3 | 命令成功；事件在注入当下可见，resume 未再触发 | 同上 |
| rewind --to-turn 40 --force，inspect 回到 40 | 完成 | 完成 |
| 注入后 / 回退后原生截图 | 已拍，但窗口仍读旧素材包 | 已拍，但窗口仍读旧素材包 |
| 对照局仍为 turn 50 | 是 | 是 |

## 留下的缺陷

1. `inject` / `rewind` 不重导出 `material_pack.json`。观察者优先读包，所以注入后截图看不到导演句，回退后截图仍停在 rewind 前的回合。
2. `inject --at-hour` 会立刻把事件写入当前回合时间线；`resume` 穿过指定小时后没有再次出现该事件。
3. 无 `R` 重载。本次按说明在 inject / rewind 之后重新启动 exe。
4. 奇幻场景启动时多份 Kenney glb 报 `colormap.png` 未提供。
5. 废土对照局 inspect 仍带一条旧 degrade：`reputation adjust failed (林禾)`。
6. 离线 resume 仍走规则回退，行动句重复「寻求补给: 觅食与进食」。

---

## pack refresh retry

日期：2026-12-30。旧副本 `*_dir` 留作证据。本次从对照局新拷 `*_dir2`，每次 inject / rewind 之后立刻 `export`。未改 `crates/` 与 `view/`。未动 `runs/wasteland_50` 与 `runs/darkfantasy_50`。

快照哈希（绝对路径）：

- `wasteland_50_dir2` → `wasteland_50_dir2_4ce4999a6870a1cd_snapshot`
- `darkfantasy_50_dir2` → `darkfantasy_50_dir2_4250ced6507c8b44_snapshot`

### 废土 dir2

```powershell
.\target\debug\app.exe inject --run-dir C:\World\theword-git\runs\wasteland_50_dir2 --config-dir C:\World\theword-git\runs\wasteland_50_dir2_cfg --text "净水站的主泵突然停转，净水短暂停供，排队的人群开始骚动。"
.\target\debug\app.exe export --run-dir C:\World\theword-git\runs\wasteland_50_dir2
```

- inject：`inject ok: eid=830 turn=50`
- export：`export ok: ... turn=50 day=6`
- inspect 末行与 `material_pack.json` 末事件都是该导演句
- 截图 `C:\World\bones-games-engine\build\theword_view_wasteland_inject.png`：**画面出现导演句**，HUD `回合 50 · 事件 830`

```powershell
.\target\debug\app.exe rewind --run-dir C:\World\theword-git\runs\wasteland_50_dir2 --config-dir C:\World\theword-git\runs\wasteland_50_dir2_cfg --to-turn 40 --force
.\target\debug\app.exe export --run-dir C:\World\theword-git\runs\wasteland_50_dir2
```

- rewind：`rewind ok: from_round=50 to_round=40`
- export：`export ok: ... turn=40 day=5`
- 截图 `C:\World\bones-games-engine\build\theword_view_wasteland_rewind.png`：**画面为回合 40**，事件 675，导演句已消失

### 奇幻 dir2

```powershell
.\target\debug\app.exe inject --run-dir C:\World\theword-git\runs\darkfantasy_50_dir2 --config-dir C:\World\theword-git\runs\darkfantasy_50_dir2_cfg --text "夜禁钟响，城堡门落下铁闸，无印信者不得出入。"
.\target\debug\app.exe export --run-dir C:\World\theword-git\runs\darkfantasy_50_dir2
```

- inject：`inject ok: eid=850 turn=50`
- export：`export ok: ... turn=50 day=6`
- inspect 与素材包都含该导演句
- 截图 `C:\World\bones-games-engine\build\theword_view_darkfantasy_inject.png`：**画面出现导演句**，HUD `回合 50 · 事件 850`

```powershell
.\target\debug\app.exe rewind --run-dir C:\World\theword-git\runs\darkfantasy_50_dir2 --config-dir C:\World\theword-git\runs\darkfantasy_50_dir2_cfg --to-turn 40 --force
.\target\debug\app.exe export --run-dir C:\World\theword-git\runs\darkfantasy_50_dir2
```

- rewind：`rewind ok: from_round=50 to_round=40`
- export：`export ok: ... turn=40 day=5`
- 截图 `C:\World\bones-games-engine\build\theword_view_darkfantasy_rewind.png`：**画面为回合 40**，事件 684

### 对照局

复查后仍为 turn 50：废土 829 事件，奇幻 849 事件。`state.json` / `events.jsonl` 哈希与切片开始前相同。export 均成功，无失败记录。

结论：补一次 `export` 之后，注入句和回退回合都能在原生窗口里看到。`inject` / `rewind` 本身仍不自动重导出素材包。

---

## inject / rewind 自动重导出

日期：2026-12-30。本次改了 `crates/app/src/commands.rs`，并新增 `crates/app/tests/inject_rewind_export.rs`。未改 `view/`。未提交 git。未拉起推理服务。未改写 `runs/wasteland_50` 与 `runs/darkfantasy_50`。观察者仍用 17:35 重建的 `C:\World\bones-games-engine\build\theword_view.exe`。

`run_inject` / `run_rewind` 在已持有的 `.world-lease` 下直接调用 `app::wiring::export_material_pack`。没有嵌套 `run_export`。导出失败时命令返回失败，不打印 `inject ok` / `rewind ok`。成功后同时刷新 `material_pack.json`、`opening.json`、`view_pack.json`。

`cargo test -p app --offline`：通过（含新测试 `inject_and_rewind_refresh_material_pack`）。`cargo build -p app --offline`：通过。

从对照局新拷 `*_dir3`。每次 inject / rewind 之后**没有**再跑手动 `export`。

快照哈希（绝对路径）：

- `wasteland_50_dir3` → `wasteland_50_dir3_4ce4989a6870a01a_snapshot`
- `darkfantasy_50_dir3` → `darkfantasy_50_dir3_4250cfd6507c8cf7_snapshot`

### 废土 dir3

```powershell
.\target\debug\app.exe inject --run-dir C:\World\theword-git\runs\wasteland_50_dir3 --config-dir C:\World\theword-git\runs\wasteland_50_dir3_cfg --text "净水站的主泵突然停转，净水短暂停供，排队的人群开始骚动。"
```

- inject：`inject ok: eid=830 turn=50`
- 未手动 export。`material_pack.json` 末事件即该导演句，clock turn=50，事件 830
- inspect 末行：`T50 #830 [act] world @ -: 净水站的主泵突然停转，净水短暂停供，排队的人群开始骚动。`
- 截图 `C:\World\bones-games-engine\build\theword_view_wasteland_dir3_inject.png`：HUD `回合 50 · 事件 830`，底部导演句可见

```powershell
.\target\debug\app.exe rewind --run-dir C:\World\theword-git\runs\wasteland_50_dir3 --config-dir C:\World\theword-git\runs\wasteland_50_dir3_cfg --to-turn 40 --force
```

- rewind：`rewind ok: from_round=50 to_round=40`
- 未手动 export。`material_pack.json` clock turn=40 day=5，事件 689，导演句已消失
- inspect：`events=689/689`，末行 `T40 #689`
- 截图 `C:\World\bones-games-engine\build\theword_view_wasteland_dir3_rewind.png`：HUD `回合 40 · 事件 675`，底部 `寻求补给: 觅食与进食`

### 奇幻 dir3

```powershell
.\target\debug\app.exe inject --run-dir C:\World\theword-git\runs\darkfantasy_50_dir3 --config-dir C:\World\theword-git\runs\darkfantasy_50_dir3_cfg --text "夜禁钟响，城堡门落下铁闸，无印信者不得出入。"
```

- inject：`inject ok: eid=850 turn=50`
- 未手动 export。`material_pack.json` 末事件即该导演句，clock turn=50，事件 850
- inspect 末行：`T50 #850 [act] world @ -: 夜禁钟响，城堡门落下铁闸，无印信者不得出入。`
- 截图 `C:\World\bones-games-engine\build\theword_view_darkfantasy_dir3_inject.png`：HUD `回合 50 · 事件 850`，底部导演句可见

```powershell
.\target\debug\app.exe rewind --run-dir C:\World\theword-git\runs\darkfantasy_50_dir3 --config-dir C:\World\theword-git\runs\darkfantasy_50_dir3_cfg --to-turn 40 --force
```

- rewind：`rewind ok: from_round=50 to_round=40`
- 未手动 export。`material_pack.json` clock turn=40 day=5，事件 699，导演句已消失
- inspect：`events=699/699`，末行 `T40 #699`
- 截图 `C:\World\bones-games-engine\build\theword_view_darkfantasy_dir3_rewind.png`：HUD `回合 40 · 事件 684`，底部 `寻求补给: 觅食与进食`

窗口 HUD 的「事件 N」取最近一条非账本事件，所以 rewind 后画面是 675 / 684，而 inspect 与素材包计数含账本行，是 689 / 699。

### `--at-hour` 实际契约

未改调度代码。把事件推迟到指定小时再写入，会改变 `inject` 立刻返回 `eid`、inspect 立刻可见的现有语义，不是这次能安全落地的小修。

真实行为：

1. `inject` 无论是否带 `--at-hour`，都立刻调用 `inject_director_event`。事件按**当前** `clock.turn` / `clock.hour` 写入 `events.jsonl`。上次 `--at-hour 18` 时世界钟是 hour=14.0，所以句子落在 T50 hour=14.0。
2. `--at-hour` 只把该 `eid` 放进 `event_queue`（可随检查点保存为 `event_queue_items`）。它不推迟正文落盘，到期时也不会再写一遍同一句导演词。
3. 到期后 `next_scheduled_turn` 在 `clock.hour >=` 预约小时时弹出该 `eid`，选出下一名存活轮转角色，给出 `(actor, Class::Director, Some(cause_eid))`。随后仍走规划回合，行动句由角色提案产生。
4. 调度顺序是：反应队列 → 到期定时事件 → 常规轮转。连续反应上限 `MAX_CONSECUTIVE_REACTIONS = 3`。

上次 `*_dir` 副本在 rewind 前的备份可以核对：

- 废土 checkpoint-1-50 已有 `event_queue_items: [{day:6, eid:831, hour:18.0}]`，事件正文 `when.hour=14.0`
- resume 三回合时钟：T51 hour=17、T52 hour=20、T53 hour=23
- T52 / T53 已经过 18 时，但三回合都是 `cause_eid=178` 的反应行动；checkpoint-1-53 里 `eid=831` 仍留在队列
- 奇幻同样：`eid=851` 在 T53 hour=23 仍未出队，三回合行动也都是 `cause_eid=178`

因此上次看到「resume 穿过 18 时后没有再次出现该事件」，符合当前契约：正文早已在 14 时写入；`--turns 3` 又被反应队列占满，到期的 Director 档还没轮到。

### 对照局

复查后仍为 turn 50、day=6、hour=14.0。`state.json` 哈希与本次开始时相同：

- wasteland `10C4B52EA950A5052D06F0D693EA47BBD201DDE74D0A7F4139D4EF57E45B1EE8`
- darkfantasy `A986D4550AD30581D9D8F6332D8765C1DFBAA813D64045C356876F43DAC9F4B7`

### 本次之后仍留下的事项

1. `--at-hour` 不推迟导演句落盘；到期只预约一次带 `cause_eid` 的 Director 档回合。反应队列可连续占 3 回合。
2. CLI 帮助已改成「立刻落盘 + 到期再开一档 Director 回合」。`inject --help` 的 `--at-hour` / `--at-day` 与该契约一致。PLAY.txt 原先已写明 `--at-hour` 不会推迟落盘，本次未改该文件。
3. 无 `R` 重载。inject / rewind 之后仍需重新启动 exe。
4. 奇幻场景启动时多份 Kenney glb 报 `colormap.png` 未提供。
5. 废土对照局 inspect 仍带一条旧 degrade：`reputation adjust failed (林禾)`。
6. 离线 resume 仍走规则回退，行动句重复「寻求补给: 觅食与进食」。
7. `*_dir` / `*_dir2` 副本与旧截图仍留在磁盘上，作为前两轮证据。

`app.exe inject --help` 现写明：事件立刻按当前时钟写入，`--at-hour` 只把该 eid 排到指定小时，到期后开一档带 `cause_eid` 的 Director 回合，不重写导演句。`--at-day` 只指定该 Director 回合的日序，缺省为当前世界日，同样不推迟落盘。
