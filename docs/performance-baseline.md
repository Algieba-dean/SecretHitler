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
| 5 | summary | 52.2 | 5584 | 12928 | 1127938 | 27816 | 2426968 | 53.8% | 1980 | 2898 | 217 | 3.83 |
| 5 | full | 192.9 | 5584 | 3632 | 316895 | 10567 | 921990 | 72.7% | 2058 | 2092 | 220 | 7.21 |
| 6 | summary | 132.3 | 7125 | 8034 | 894463 | 22194 | 2470770 | 69.1% | 2174 | 2194 | 191 | 3.82 |
| 6 | full | 360.5 | 7125 | 2709 | 301534 | 7852 | 874140 | 72.5% | 1201 | 1281 | 193 | 8.50 |
| 7 | summary | 89.8 | 7501 | 8016 | 939492 | 23206 | 2719786 | 72.4% | 2049 | 2115 | 164 | 3.84 |
| 7 | full | 333.0 | 7501 | 2402 | 281477 | 7426 | 870342 | 77.3% | 2090 | 2074 | 162 | 9.44 |
| 8 | summary | 64.4 | 8923 | 6531 | 910506 | 19519 | 2721324 | 74.7% | 1273 | 1319 | 161 | 3.82 |
| 8 | full | 255.9 | 8923 | 2018 | 281312 | 6491 | 904930 | 80.4% | 1279 | 1295 | 161 | 11.43 |
| 9 | summary | 371.1 | 10152 | 5883 | 933148 | 16818 | 2667676 | 71.5% | 1314 | 1337 | 159 | 3.84 |
| 9 | full | 857.6 | 10152 | 1732 | 274725 | 5428 | 860940 | 78.3% | 1313 | 1348 | 160 | 13.11 |
| 10 | summary | 122.5 | 11225 | 5082 | 891343 | 14967 | 2624993 | 73.6% | 1268 | 1293 | 136 | 3.87 |
| 10 | full | 458.7 | 11225 | 1558 | 273336 | 4862 | 852698 | 78.0% | 1249 | 1273 | 131 | 15.23 |

## 观察说明

- **吞吐与记录开销**：`summary` 模式单线程约 `89万–113万` 行动/秒（`5082–12928` 局/秒），4 线程约 `243万–272万` 行动/秒（`14967–27816` 局/秒）。开启 `full` 记录（含重放校验、周期性快照与 CRC32）后，单线程约为 `summary` 的 `28%–34%`，4 线程约为 `32%–38%`。
- **并行效率**：`eff (%) = (w4_throughput / (4 × w1_throughput)) × 100%`。4 线程在 5 人 `summary`（单局耗时最短、线程创建占比高）为 `53.8%`，其余配置在 `69.1%–80.4%`。
- **克隆、分叉与观察**：`clone` 与 `fork` 在中局（第 30 步）约 `1.2–2.9 µs`（`fork` 直接调用 `clone`）；`observe(Seat(0))`（现已包含 `legal_actions`）约 `131–220 ns`。部分行（如 `5-summary`、`5-full`、`6-summary`、`7-summary`、`7-full`）的微基准波动来自 Criterion 10 样本与 Windows 大小核调度抖动。
- **内存占用**：64 局 `summary` 模式下进程峰值工作集稳定在 `3.82–3.87 MiB`；`full` 模式随人数与历史长度增至 `7.21–15.23 MiB`。
