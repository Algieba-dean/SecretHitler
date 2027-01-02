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

`new_game(Config { seed: Some(7), ..Config::new(7) })` 默认采用规则版本 1 与 A 组。座位从 0 开始，牌序从顶到底。`game-core::new_game` 保持纯确定性，要求调用方提供 `Config.seed`（缺失时返回 `Error::Seed`）；`game-sim::resolve_seed`、`game-sim::run_random` 和 Python 的 `new_game` / `run_random` 在省略种子时自动从操作系统获取。指定开局时以实际分配为准。审计通过 `Game::seed` 和 `Game::opening` 保留两者，跨版本回放应以实际分配为准。`observe` 和 `step` 均返回对应座位的观察结果（含 `legal_actions`），策略仅接收自己座位的观察与合法选项。

### 从 Windows 干净检出构建 Python 绑定

在上述 Rust 环境安装 x64 CPython 3.12、uv 0.6.10 和 Node.js 22 或 24（Pyright 使用）。仓库根包是 uv 工作区首个成员。以下命令使用锁定的 maturin 构建 PyO3 扩展。每次修改 Rust 或切换工作树后重新执行第一行，避免使用旧扩展。

```powershell
uv sync --locked --reinstall-package game-python
uv run --locked python -c "from game_python import new_game; new_game(5)"
uv run --locked ruff check tests/python game_python.pyi examples
uv run --locked ruff format --check tests/python game_python.pyi examples
uv run --locked pyright
uv run --locked pytest
cargo test --locked -p game-core --test election
```

用 `uv run --locked python` 启动解释器，按以下示例推进一次 A 组选举。

```python
from game_python import new_game

game = new_game(5, rules=1, group="A", seed=7)
president = game.observe(0)["public"]["president"]
game.step(president, game.legal_actions(president)[0])
for seat in range(5):
    view = game.step(seat, {"Vote": "Yes"})
print(view["public"]["last_government"])
```

`game` 仅交给可信控制器。策略只接收自己的 `observe(seat)` 和 `legal_actions(seat)` 返回值。行动遵循 Rust serde 枚举表示，例如 `{"Nominate": 1}`。使用原生字典、列表、字符串和非负整数，省略种子或传入 `None` 可自动取种。控制器可通过 `seed()` 和 `opening()` 获取审计输入，用 `new_game(5, opening=...)` 重用实际分配。格式错误抛出 `ValueError("InvalidInput")`，规则错误沿用核心错误名，例如 `ValueError("IllegalAction")`。

Rust 的 `tie_reveals_in_seat_order_rotates_and_leaves_no_trace_of_rejected_inputs` 和 Python 的 `test_tie_reveals_together_in_seat_order` 使用相同的六人开局和首轮平票脚本，各自核对手写预期。pytest 还会通过 Hypothesis 在 5–10 人局比较插入非法行动前后的结果。

立法阶段通过同一个 `step` 提交弃牌。玩家只能看到自己的 `hand` 和可见历史。控制器可用 `policies()`、`shuffles()` 审计牌堆与实际洗牌结果，使用 `step_with_shuffle(seat, action, order)` 在触发洗牌的一步指定自顶到底的新牌序。通过 `is_terminal()` 和 `outcome()` 检查终局，终局前结果为 `None`。

### 从决策点创建独立分支

可信控制器可在任意行动前保存完整快照。位置从 0 开始，每次成功行动加一，包括尚未揭晓的每张选票。策略只取得各自的观察与合法行动。固定真实身份和牌序的分支只用于全知视角分析，不能直接估算玩家视角行动胜率。

```python
from game_python import new_game, restore

game = new_game(5, seed=7)
president = game.opening()["president"]
game.step(president, game.legal_actions(president)[0])
checkpoint = game.snapshot()
first = restore(checkpoint)
second = first.fork()
first.step(0, {"Vote": "Yes"})
second.step(0, {"Vote": "No"})
assert game.position() == 1
```

Rust 对应 `game.snapshot()`、`Game::restore(&checkpoint)`、`game.fork()` 和 `game.position()`。内存快照直接复制完整状态。外部 JSON 快照和 Python 字典按快照版本 1、规则版本 1 和 A 组校验，使用实际开局、行动和洗牌结果重新核对完整状态。后续洗牌由种子和已洗牌次数决定。缺失或不一致的记录会被拒绝。校验不证明数据来源，保管快照时须保护全部私有信息。

用 `cargo test --locked -p game-core --test legislation snapshot` 复验未揭选票、手牌、洗牌和损坏输入。重建扩展后用 `uv run --locked pytest -k snapshot` 验证 Python 接口。

### 保存和重放本地完整记录

可信控制器按需调用 `game.record()` 生成 UTF-8 JSON Lines 文本。写入时保留原始行内容，支持 LF 和 CRLF。完整记录含私有数据，不能提供给策略。只需统计时用 `game.summary()`，其中 `kind="summary"`、`replayable=false`，含行动数 `length` 和结果 `outcome`。

```python
from pathlib import Path
from game_python import new_game

game = new_game(5)
p = game.opening()["president"]
game.step(p, game.legal_actions(p)[0])
game.step(0, {"Vote": "Yes"})
Path("game.jsonl").write_text(game.record(), encoding="utf-8")
```

可在另一个进程里打开该文件。位置 0 是开局，位置 i 包括第 i 个已接受行动原子地产生的全部事件。改变第 i 个行动从位置 i − 1 开始。

```python
from pathlib import Path
from game_python import load_record

replay = load_record(Path("game.jsonl").read_text(encoding="utf-8"))
branch = replay.at(1)
branch.step(0, {"Vote": "No"})
assert replay.at(2).observe(0)["history"][-1] == {"Voted": "Yes"}
assert replay.from_start(2).observe(0) == replay.at(2).observe(0)
```

Rust 用 `Game::record()`、`Game::summary()` 和 `Replay::load(&text)`。两端均用 `position()` 读取末尾位置，`at(i)` 返回独立控制器，从最近的已验证快照最多再推进 31 步，`from_start(i)` 从开局重放。生成和加载各自从实际开局走一遍，关闭记录时无周期快照开销。

格式版本 1 的首行保存规则、组别、种子、实际身份、首任总统、牌序和行动数。后续行按行动位置保存座位、行动、各座位新增事件、实际洗牌结果、终局结果，每 32 步附完整快照。载入时逐行重建并比较规范编码和 CRC32，缺失洗牌不会回退到种子。请勿重新排版或改变字段顺序。校验可发现意外损坏，无法认证来源。位置错误通过 Rust `ReplayError.position` 或 Python `ValueError` 报告，首行为位置 0。

运行 `cargo test --locked -p game-core --test legislation record`。按上文重建绑定后运行 `uv run --locked pytest tests/python/test_record.py`，验证写入进程退出后的两种重放方式及独立分支。

### A 组随机单局与异常复现

Rust 入口为 `game_sim::run_random(config, policy_seed, max_steps)`，返回 `Result<Run, game_core::Error>`。配置沿用 `game_core::Config`。成功时控制器位于 `run.game`，策略种子位于 `run.policy_seed`，异常详情位于 `run.anomaly`。正常完成时异常为空，按需调用 `game.record()` 保存完整记录。批量调用时每局创建独立的控制器和随机流。

Python 的 `run_random` 接受 `new_game` 的全部配置和两个可选关键字参数 `policy_seed`、`max_steps`。环境种子和策略种子省略时各自从操作系统获取。策略种子派生各座位独立的采样流。控制器按座位顺序提交秘密选票，随机玩家只收到本座位非空的合法选项并均匀采样，无需查看历史。种子、记录和返回的控制器仅供审计。

```python
import json
from pathlib import Path
from game_python import run_random

game, policy_seed, failure = run_random(7)
if failure is None:
    print(game.summary(), game.seed(), policy_seed)
else:
    Path("failure.json").write_text(json.dumps(failure), encoding="utf-8")
```

默认上限为 512 次成功行动（Rust 的 `DEFAULT_MAX_STEPS`）。若最后一步已分胜负则正常结束。仍未终局时返回 `StepLimit` 异常，若没有可行动者则返回 `NoLegalAction`，均无胜者。把上例改成 `run_random(8, seed=7, policy_seed=19, max_steps=35)` 可复现超限。在另一个进程读取保存的规则版本、人数、组别、种子、差异和实际行动前缀。

```python
import json
from pathlib import Path
from game_python import load_record

failure = json.loads(Path("failure.json").read_text(encoding="utf-8"))
prefix = load_record(failure["record"]).at(failure["position"])
print(failure["expected"], failure["actual"], prefix.outcome())
```

快照和完整记录还原规则状态。要用相同策略复跑，同一构建下从开局传入两个种子和原配置。若指定了实际开局，需一并传入 `opening`。跨版本复盘使用实际记录。

```powershell
cargo test --locked -p game-core --test terminal --test legislation --test execution
cargo test --locked -p game-sim
uv sync --locked --reinstall-package game-python
uv run --locked pytest tests/python/test_random.py
```

首条命令复用手写合法脚本验证五蓝、六红、希特勒当选与被处决。第二条默认用 proptest 生成 16 对种子，每对覆盖 5–10 人，按记录逐步核对法案、身份、出局和阶段约束。审计断言失败时在 `target/random-failure.json` 写入复现前缀与差异，缩减期间更新文件。该文件含私有数据。最后一条验证写入进程退出后恢复异常并用同一组种子跑完全局。B 组未实现。

### 从 Python 批量运行 A 组对局

重建 Python 扩展后运行以下命令。示例用三个 Rust 线程分别推进 5–10 人各一局，打印行动数、胜方与原因，再重放七人局。

```powershell
uv run --locked python examples/batch.py
cargo test --locked -p game-sim --test batch
uv run --locked pytest tests/python/test_batch.py
```

同一人数可直接指定局数，任务标识从字符串 `"0"` 开始。也可按字符串标识提交任务字典，每项接受与 `run_random` 相同的参数。两种形式互斥。

```python
from game_python import run_batch, load_record

stats = run_batch(players=7, games=100, workers=4)
print(len(stats["results"]), len(stats["anomalies"]))

tasks = {
    "first": {"players": 7, "seed": 31, "policy_seed": 17},
    "second": {"players": 10, "seed": 32, "policy_seed": 18},
}
batch = run_batch(tasks, workers=2, mode="full")
row = batch["results"]["first"]
print(row["summary"]["outcome"], row["summary"]["length"])
replay = load_record(batch["records"][row["record_ref"]])
```

`workers` 默认 1，须为正整数。绑定释放 GIL，Rust 的 `game_sim::run_batch` 按提交顺序轮转分派任务，最多每局一个线程。每局独立调用 `run_random`。结果按任务标识查找，忽略返回顺序。每个正常结果保留实际环境种子 `seed` 和策略起点 `policy_seed`。需要复跑时一并保留原配置。

默认 `mode="summary"` 只生成正常对局摘要，`record_ref` 为空。`"full"` 另将完整 JSON Lines 放入本批次内存表 `records`，仅完整记录可重放。大量对局建议分批取回，避免完整记录占用过多内存。

格式错误会拒绝整批输入。规则拒绝的配置按任务保留在 `anomalies`，含原始配置与 `actual` 错误名。超过行动预算或没有合法行动的对局同样单列，两种模式都保留两个种子和可重放的 `record` 前缀。调用者负责保存这些私有数据。运行 `uv run --locked python examples/batch.py --max-steps 2` 可演示异常留存，示例写入独立的 `target/batch-*.json` 后以状态 1 退出。

### A 组回归矩阵与 Release 性能基线

- [阶段一正确性验收报告](acceptance-report.md)：5–10 人 A 组覆盖矩阵、信息隔离与跨接口一致性结果（B 组留待 #17）。
- [Windows Release 性能基线报告](performance-baseline.md)：Criterion 与工作集内存实测结果及硬件/配置说明。

```powershell
uv run --locked pytest tests/python/test_matrix.py
powershell -ExecutionPolicy Bypass -File .\scripts\baseline.ps1
```
