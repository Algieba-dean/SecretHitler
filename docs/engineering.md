# 开发与技术栈

首期仅支持本机 Windows 原生开发。使用 uv、Cargo 和 pnpm 管理各自的依赖，启用相应模块时提交锁文件。当前不要求 Docker、Linux 或 macOS 支持。

## 架构决策

- [独立的 Rust 规则引擎与 Python 研究工具](adr/0001-independent-rules-engine.md)
- [确定性推进、重放与分叉](adr/0002-replay-and-forks.md)
- [本地实验与对局分析](adr/0003-local-research-data.md)
- [单局、批量模拟和 Python 绑定的边界](adr/0004-simulation-boundaries.md)
- [可变状态、显式分叉与随机输入](adr/0005-mutable-state-explicit-forks.md)
- [用顺序讨论圈与圈末行动子步调度公开交流](adr/0006-discussion-scheduling.md)
- [在内核集成因子化结构化交流并旁路记录模型判断](adr/0007-communication-architecture.md)

## 模块与工具

| 领域 | 选择 |
|---|---|
| 对局 | Rust 规则核心和批量模拟，PyO3 与 maturin 连接 Python，原生接口优先，另提供 PettingZoo 适配器 |
| 研究 | Python、uv、PyTorch，自定义多智能体训练和评测流程，算法另行决策 |
| 存储 | SQLite 管理实验，Parquet 保存对局，DuckDB 分析数据，TOML 配置，JSON 调试 |
| 模型 | Safetensors 保存推理权重，PyTorch 检查点保存续训所需状态 |
| 研究输出 | 中文 Markdown 报告，PNG 和 SVG 图表 |
| 本地服务 | FastAPI 与 WebSocket，默认只监听本机。训练生命周期独立于浏览器 |
| 界面 | React、TypeScript、Vite、Tailwind CSS、Apache ECharts、TanStack Query、pnpm。使用 impeccable 设计和打磨界面 |

## 环境要求

Windows x64 安装：
- Visual Studio Build Tools（C++ 桌面开发工作负载）与 Windows SDK
- `rustup` stable MSVC 工具链及组件：`rustup component add rustfmt clippy`
- x64 CPython 3.12、`uv 0.6.10`、Node.js 22 或 24（供 Pyright 使用）

`uv` 在 [pyproject.toml](../pyproject.toml) 中固定 `link-mode = "copy"`，避免跨盘硬链接警告。仓库根目录 `.gitattributes` 统一换行符为 LF。

若本机 Windows `.git` 目录所有权与当前用户不同，执行一次：

```powershell
git config --global --add safe.directory E:/Code/SecretHitler
```

多 worktree 并行开发时，可选装 `sccache` 并设置 `RUSTC_WRAPPER=sccache` 复用 Rust 编译缓存，显著缩短冷编译耗时。

## 统一检查入口

CI（[.github/workflows/core.yml](../.github/workflows/core.yml)）、pre-commit（[.pre-commit-config.yaml](../.pre-commit-config.yaml)）与本地开发共用 [scripts/check.ps1](../scripts/check.ps1)。**每次修改 Rust 或切换 worktree 后先重装 `game-python`**（默认完整模式自动执行）。

```powershell
# 仅检查纯 Rust 核心（无需 Python，禁止 OsRng/ThreadRng）
powershell -ExecutionPolicy Bypass -File scripts/check.ps1 -CoreOnly

# 全量检查：fmt + clippy + cargo test + uv sync + LF 检查 + import/demo 冒烟 + ruff + pyright + pytest（含 packages/research）
powershell -ExecutionPolicy Bypass -File scripts/check.ps1

# 跳过扩展重构建或输出详细测试日志
powershell -ExecutionPolicy Bypass -File scripts/check.ps1 -SkipBuild
powershell -ExecutionPolicy Bypass -File scripts/check.ps1 -VerboseOutput
```

可用 `uv tool install pre-commit` 安装提交前检查，再运行 `pre-commit install` 与 `pre-commit run --all-files`。

## 参考与报告

- [Python 对局接口、重放与批量模拟](python-api.md)：逐步操作、快照分叉、JSONL 重放、随机单局与批量运行示例
- [阶段一正确性验收报告（A 组）](acceptance-report.md)：5–10 人规则覆盖矩阵、信息隔离与跨接口一致性
- [阶段一 Windows Release 性能基线报告](performance-baseline.md)：A 组 Criterion 与工作集内存实测结果及复跑命令
- [阶段二正确性验收报告（A/B 跨组）](phase2-acceptance-report.md)：5–10 人 A/B 跨组规则矩阵、隐私与 `public_id` 零泄漏、10 类消融、v1 兼容、旁路判断隔离与离线指标验收
- [阶段二 Windows Release 性能基线报告](phase2-performance-baseline.md)：A 组回归及 B 组紧凑/标准配置实测结果与复跑命令
- [代码审查标准](../CODING_STANDARDS.md)：供 `code-review` 使用的设计与边界判断标准

```powershell
# 可运行演示与 Release 性能基线（Criterion 过程日志默认写入 target/criterion/bench.log）
uv run --locked python examples/batch.py
uv run --locked python examples/group_b_demo.py
uv run --locked python examples/replay.py play target/game.jsonl --players 7 --seed 7 --policy-seed 19
powershell -ExecutionPolicy Bypass -File scripts/baseline.ps1
```
