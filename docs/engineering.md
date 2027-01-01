# 开发与技术栈

首期仅支持本机 Windows 原生开发。使用 uv、Cargo 和 pnpm 管理各自的依赖，启用相应模块时提交锁文件。当前不要求 Docker、Linux 或 macOS 支持。本文记录已选方案，具体工具随模块逐步接入。

## 架构决策

- [独立的 Rust 规则引擎与 Python 研究工具](adr/0001-independent-rules-engine.md)
- [确定性推进、重放与分叉](adr/0002-replay-and-forks.md)
- [本地实验与对局分析](adr/0003-local-research-data.md)
- [单局、批量模拟和 Python 绑定的边界](adr/0004-simulation-boundaries.md)
- [可变状态、显式分叉与随机输入](adr/0005-mutable-state-explicit-forks.md)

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

## 质量检查

- Rust 使用 rustfmt、Clippy、proptest 和 Criterion。Python 使用 Ruff、Pyright、pytest 和 Hypothesis。
- 前端使用 Vitest 与 Playwright。使用 pre-commit 和 GitHub Actions 按模块启用检查，首期以 Windows 为验收平台。
- 从统一对局入口验证法案守恒、身份名额、出局限制、合法行动、信息隔离与重放一致性。随机对局在明确的阶段期限与合法行动条件下检查终局，触及测试步数上限时保留复现记录，不判为正常胜负。

### 独立构建与检查 Rust 核心

Windows x64 安装 Visual Studio Build Tools 的 C++ 桌面开发工作负载、Windows SDK 和 rustup 的 stable MSVC 工具链。在仓库根目录执行以下 PowerShell 命令。首次构建需下载锁文件列出的依赖。

```powershell
rustup component add rustfmt clippy
cargo test -p game-core --locked
cargo fmt -p game-core --check
cargo clippy -p game-core --locked --all-targets -- -D warnings
```

可用 `uv tool install pre-commit` 安装提交检查工具，再运行 `pre-commit install` 和 `pre-commit run --all-files`。单独复验开局场景用 `cargo test -p game-core --locked --test opening`。

`new_game(Config::new(7))` 默认采用规则版本 1 与 A 组。座位从 0 开始，牌序从顶到底。可信控制器按需设置 `Config.seed` 与 `Config.opening`，省略种子时自动从操作系统获取，指定开局时以实际分配为准。审计通过 `Game::seed` 和 `Game::opening` 保留两者，跨版本回放应以实际分配为准。策略仅接收自己座位的 `observe` 与 `legal_actions` 结果。
