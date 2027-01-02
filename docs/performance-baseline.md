# Windows Release 性能基线报告（阶段一）

本报告记录 [第一阶段 Spec #27](https://github.com/Algieba-dean/SecretHitler/issues/27) 与 [开发票 #42](https://github.com/Algieba-dean/SecretHitler/issues/42) 在本机 Windows 原生 Release 构建下的实测基线数据。依据规格约定，首轮性能基线**不设未经实测的吞吐门槛**，仅记录可复跑的测量配置、环境与结果，供后续训练预算决策参考。正确性验收见 [阶段一正确性验收报告](acceptance-report.md)。

## 测量环境与配置

- **操作系统**：Microsoft Windows 11 专业版 (`10.0.22631`)
- **处理器**：13th Gen Intel(R) Core(TM) i7-13700KF（16 核 / 24 逻辑线程）
- **内存**：63.8 GiB
- **工具链**：`rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)`
- **基准工具**：Criterion `0.5`（`default-features = false`），`sample_size = 10`，`warm_up_time = 100ms`，`measurement_time = 500ms`，`nresamples = 10000`；计时取中位数 `median.point_estimate`
- **工作负载**：`crates/game-sim/benches/acceptance.rs`
  - 单局与批量使用固定种子 `seed = 31..95`、`policy_seed = 117..181`（每人数 64 局，`DEFAULT_MAX_STEPS = 512`）
  - `summary` 模式仅生成对局摘要；`full` 模式额外生成带每 32 步快照与 CRC32 的完整 UTF-8 JSON Lines 记录
  - `clone`、`fork`、`observe` 在 `Replay::load(...).at(min(30, position))` 的中局控制器上测量
  - `peak WS (MiB)` 由独立的 `crates/game-sim/examples/working_set.exe` 在 1 线程跑完并保持 64 局结果存活时采集 Windows 进程 `PeakWorkingSet64`
- **复跑命令**：

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\baseline.ps1
```

## 实测结果

| n | mode | single (µs) | actions (64g) | w1 games/s | w1 actions/s | w4 games/s | w4 actions/s | eff (%) | clone (ns) | fork (ns) | observe (ns) | peak WS (MiB) |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 5 | summary | 53.3 | 5584 | 13337 | 1163684 | 28415 | 2479241 | 53.3% | 1095 | 2035 | 215 | 3.81 |
| 5 | full | 186.0 | 5584 | 3625 | 316320 | 10739 | 937014 | 74.1% | 2041 | 2061 | 218 | 7.19 |
| 6 | summary | 123.1 | 7125 | 8061 | 897422 | 22739 | 2531446 | 70.5% | 1206 | 1284 | 193 | 3.82 |
| 6 | full | 389.4 | 7125 | 2702 | 300793 | 7987 | 889171 | 73.9% | 2145 | 2198 | 195 | 8.57 |
| 7 | summary | 131.3 | 7501 | 7976 | 934802 | 23325 | 2733741 | 73.1% | 2124 | 2154 | 163 | 3.83 |
| 7 | full | 376.3 | 7501 | 2463 | 288646 | 7577 | 888100 | 76.9% | 1190 | 1272 | 162 | 9.33 |
| 8 | summary | 88.6 | 8923 | 6643 | 926210 | 19579 | 2729720 | 73.7% | 1213 | 1237 | 160 | 3.84 |
| 8 | full | 291.7 | 8923 | 2043 | 284772 | 6592 | 919098 | 80.7% | 1274 | 1288 | 161 | 11.42 |
| 9 | summary | 227.3 | 10152 | 5959 | 945282 | 16865 | 2675269 | 70.8% | 1288 | 1338 | 159 | 3.82 |
| 9 | full | 807.2 | 10152 | 1774 | 281377 | 5679 | 900859 | 80.0% | 1275 | 1312 | 158 | 13.15 |
| 10 | summary | 163.6 | 11225 | 5119 | 897799 | 15427 | 2705750 | 75.3% | 1244 | 1271 | 131 | 3.85 |
| 10 | full | 517.6 | 11225 | 1550 | 271821 | 4844 | 849639 | 78.1% | 1251 | 1283 | 133 | 15.08 |

## 观察说明

- **吞吐与记录开销**：`summary` 模式单线程约 `90万–116万` 行动/秒（`5119–13337` 局/秒），4 线程约 `248万–273万` 行动/秒（`15427–28415` 局/秒）。开启 `full` 记录（含重放校验、周期性快照与 CRC32）后，单线程约为 `summary` 的 `29%–34%`，4 线程约为 `31%–38%`。
- **并行效率**：`eff (%) = (w4_throughput / (4 × w1_throughput)) × 100%`。4 线程在 5 人 `summary`（单局耗时最短、线程创建占比高）为 `53.3%`，其余配置在 `70.5%–80.7%`。
- **克隆、分叉与观察**：`clone` 与 `fork` 在中局（第 30 步）约 `1.1–2.2 µs`（`fork` 直接调用 `clone`）；`observe(Seat(0))` 约 `131–218 ns`。部分行（如 `5-full`、`6-full`、`7-summary`）的微基准波动来自 Criterion 10 样本与 Windows 大小核调度抖动。
- **内存占用**：64 局 `summary` 模式下进程峰值工作集稳定在 `3.81–3.85 MiB`；`full` 模式随人数与历史长度增至 `7.19–15.08 MiB`。
