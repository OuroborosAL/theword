# 高科技都市废土

灰盒场景与模型，给 Bones 本地画面用。每个地点一份 `.scene`，共用下面的 `.txt` 配方。

把本目录当作资源文件夹。场景里的 `model file=` 只写文件名。

## 地点

| 地点 | 文件 |
| --- | --- |
| 中央车站 | `central_station.scene` |
| 废弃商场 | `abandoned_mall.scene` |
| 地下诊所 | `underground_clinic.scene` |
| 数据塔 | `data_tower.scene` |
| 净水站 | `water_plant.scene` |
| 黑市巷 | `black_market_alley.scene` |
| 屋顶农场 | `rooftop_farm.scene` |
| 封锁桥 | `sealed_bridge.scene` |

## 共用配方

`pier.txt` 桥墩，`road_deck.txt` 高架路段，`neon_sign.txt` 残存霓虹，`glass_shards.txt` 碎玻璃，`rubble.txt` 混凝土碎块，`drum.txt` 锈桶，`barrier.txt` 路障，`fence.txt` 铁丝网，`wreck_car.txt` 废车，`server_rack.txt` 机柜，`water_tank.txt` 水箱，`planter.txt` 种植槽，`stall.txt` 黑市摊，`clinic_bed.txt` 病床，`antenna.txt` 天线，`shutter.txt` 卷帘门。

## 本地检查

在 `C:\World\bones-games-engine`，用已装好的 Windows 工具链：

```powershell
sh tools/blood build model_demo.main -o build/model_demo.exe
build\model_demo.exe check C:\World\theword-git\view\recipes\wasteland\pier.txt
```

场景用本地 `scene_view.exe`。`SCENES` 指到本目录，`SCENE` 为地点文件名（不含 `.scene`），`BONES_HEADLESS=1`。
