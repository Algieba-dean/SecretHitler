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
| 5 | summary | 53.3 | 5584 | 12703 | 1108295 | 29185 | 2546390 | 57.4% | 1093 | 1108 | 218 | 4.04 |
| 5 | full | 188.9 | 5584 | 3605 | 314498 | 10601 | 924937 | 73.5% | 2053 | 2063 | 215 | 7.15 |
| 6 | summary | 128.6 | 7125 | 8993 | 1001154 | 23007 | 2561316 | 64.0% | 2205 | 2213 | 237 | 3.80 |
| 6 | full | 382.3 | 7125 | 2754 | 306635 | 8170 | 909577 | 74.2% | 2155 | 2199 | 190 | 8.62 |
| 7 | summary | 130.9 | 7501 | 7976 | 934842 | 23443 | 2747600 | 73.5% | 1196 | 1209 | 163 | 3.83 |
| 7 | full | 382.1 | 7501 | 2390 | 280078 | 7637 | 895028 | 79.9% | 1176 | 1199 | 163 | 9.39 |
| 8 | summary | 105.9 | 8923 | 7471 | 1041582 | 20222 | 2819321 | 67.7% | 1204 | 1214 | 162 | 3.86 |
| 8 | full | 286.8 | 8923 | 2132 | 297264 | 6502 | 906553 | 76.2% | 1205 | 1287 | 162 | 11.26 |
| 9 | summary | 267.3 | 10152 | 6091 | 966237 | 17002 | 2696948 | 69.8% | 1280 | 1307 | 159 | 3.84 |
| 9 | full | 750.8 | 10152 | 1882 | 298460 | 5772 | 915629 | 76.7% | 1290 | 1337 | 162 | 13.16 |
| 10 | summary | 123.2 | 11225 | 5808 | 1018615 | 15257 | 2676005 | 65.7% | 1282 | 1293 | 135 | 3.87 |
| 10 | full | 455.6 | 11225 | 1614 | 283114 | 4873 | 854688 | 75.5% | 2189 | 2229 | 132 | 15.22 |

## 观察说明

- **吞吐与记录开销**：`summary` 模式单线程约 `93万–111万` 行动/秒（`5808–12703` 局/秒），4 线程约 `255万–282万` 行动/秒（`15257–29185` 局/秒）。开启 `full` 记录（含重放校验、周期性快照与 CRC32）后，单线程约为 `summary` 的 `28%–31%`，4 线程约为 `32%–36%`。
- **并行效率**：`eff (%) = (w4_throughput / (4 × w1_throughput)) × 100%`。4 线程在 5 人 `summary`（单局耗时最短、线程创建占比高）为 `57.4%`，其余配置在 `64.0%–79.9%`。
- **克隆、分叉与观察**：`clone` 与 `fork` 在中局（第 30 步）约 `1.1–2.2 µs`（`fork` 直接调用 `clone`）；`observe(Seat(0))` 约 `132–237 ns`。部分行（如 `5-full`、`6-summary`、`6-full`、`10-full`）的微基准波动来自 Criterion 10 样本与 Windows 大小核调度抖动。
- **内存占用**：64 局 `summary` 模式下进程峰值工作集稳定在 `3.80–4.04 MiB`；`full` 模式随人数与历史长度增至 `7.15–15.22 MiB`。
