# 第一阶段正确性验收报告（A 组，规则版本 1）

本报告记录 [第一阶段 Spec #27](https://github.com/Algieba-dean/SecretHitler/issues/27) 与 [开发票 #42](https://github.com/Algieba-dean/SecretHitler/issues/42) 在 Windows 原生环境下的正确性验收结果。性能基线见独立的 [Windows Release 性能基线报告](performance-baseline.md)。

## 范围与版本

- **规则版本**：`rules = 1`
- **实验组**：`group = "A"`（无交流组）
- **支持人数**：5、6、7、8、9、10 人
- **平台**：Microsoft Windows 11 专业版 (10.0.22631)，x64 CPython 3.12.8，`rustc 1.100.1`，`cargo 1.100.1`，`uv 0.6.10`
- **基线提交**：`spec27/integration`（含 #28–#42 及两轮双轴 Code Review 修复与重构）
- **留待后续**：**B 组**（结构化公开交流、发言调度与虚假声明）由 [#17](https://github.com/Algieba-dean/SecretHitler/issues/17) 实施；[#1](https://github.com/Algieba-dean/SecretHitler/issues/1) 在 B 组完成跨组回归前保持开放。未实现强化学习训练、神经网络、数据库或前端。

## 自动化验证结果

| 检查项 | 命令 | 结果 |
|---|---|---|
| Rust 格式 | `cargo fmt --all --check` | 通过 |
| Rust 静态检查 | `cargo clippy --workspace --locked --all-targets -- -D warnings` | 通过（0 警告） |
| Rust 单元、集成与属性测试 | `cargo test --workspace --locked` | **49 通过，0 失败**（`game-core` 42，`game-sim` 7，含 `proptest` 16 组 × 6 种人数 = 96 局逐步审计） |
| Python 扩展构建 | `uv sync --locked --reinstall-package game-python` | 通过（PyO3 + maturin 1.9.6 锁定构建） |
| Python 静态检查 | `uv run --locked ruff check tests/python game_python.pyi examples` | 通过（All checks passed） |
| Python 格式检查 | `uv run --locked ruff format --check tests/python game_python.pyi examples` | 通过（15 files already formatted） |
| Python 类型检查 | `uv run --locked pyright` | 通过（0 errors, 0 warnings，含 `tests/python` 与 `examples`） |
| Python 黑盒验收与属性测试 | `uv run --locked pytest` | **100 通过，0 失败**（含 `test_matrix.py` 55 项与 Hypothesis 非法行动隔离） |
| 批量与复盘端到端演示 | `uv run --locked python examples/batch.py` 及 `examples/replay.py play/view/fork` | 通过 |

## 5–10 人 A 组规则验收矩阵（对照 #1）

所有场景均经统一公开入口（`new_game`、`observe`、`legal_actions`、`step` / `step_with_shuffle`、`snapshot` / `restore` / `fork`、`record` / `load_record`）执行。版图不提供的权力已验证被拒绝（标记为“不可用已拒”），B 组均标为“留待 #17”，不计入 A 组通过。

| #1 场景 | 5 人 | 6 人 | 7 人 | 8 人 | 9 人 | 10 人 | 主要验证来源 |
|---|---|---|---|---|---|---|---|
| 初始化（名额、牌堆、首任总统、知情范围、种子复现） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `opening.rs`、`test_matrix.py::setup_and_terms` |
| 非法操作（非行动者、自提名、重复投票、越阶段权力、非法配置、无副作用） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `election.rs`、`test_game.py`、`test_matrix.py` |
| 任期（连续两次落选不覆盖、五人/更少仅限上届总理、版图锁定） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `legislation.rs`、`execution.rs`、`test_matrix.py::setup_and_terms` / `execution` |
| 投票（秘密提交不泄密、平票失败、最小多数当选、同时按座位序揭票） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `election.rs`、`test_matrix.py::ballots` |
| 混乱（连续三次失败、忽略一次性权力、清零解限、永久门槛与胜负） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `chaos.rs`、`test_chaos.py`、`test_matrix.py::chaos_blue` / `chaos_red` |
| 当选检查（两红与三红边界、三红后希特勒当选立即结束、非希特勒公开排除） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `terminal.rs`、`test_matrix.py::threshold` |
| 立法（三选二、二选一、仅本人见手牌、规范排序防传信、拒绝附加消息） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `legislation.rs`、`test_matrix.py::paired` |
| 洗牌（余三不洗、余二才洗、混乱余 0/1/2 约定、已通过法案不回堆） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `legislation.rs`、`chaos.rs`、`veto.rs`、`test_matrix.py::recycle` |
| 调查党籍（仅揭示党籍、希特勒与法西斯同党、全局不可重复） | 不可用已拒 | 不可用已拒 | 通过（第 2 格） | 通过（第 2 格） | 通过（第 1–2 格） | 通过（第 1–2 格） | `intelligence.rs`、`test_intelligence.py`、`test_matrix.py::execution` |
| 特别选举（可指派任期受限者为总统、禁自指、无论成败恢复原轮转、可连任两次） | 不可用已拒 | 不可用已拒 | 通过 | 通过 | 通过 | 通过 | `special_election.rs`、`test_intelligence.py`、`test_matrix.py::execution` |
| 偷看法案（仅总统可见、顶三张顺序不变、与后续抽牌一致） | 通过 | 通过 | 不可用已拒 | 不可用已拒 | 不可用已拒 | 不可用已拒 | `intelligence.rs`、`test_intelligence.py`、`test_matrix.py::execution` / `recycle` |
| 处决（仅希特勒终局、其他身份/党籍保密、出局者禁投禁选、轮转与多数按存活计） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `execution.rs`、`test_execution.py`、`test_matrix.py::execution` |
| 否决权（四红拒请、五红解锁、拒后必立法且禁再请、同意推进追踪器及联动混乱） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `veto.rs`、`test_veto.py`、`test_matrix.py::veto_two` |
| 信息隔离（成对局面隐藏身份/牌序/弃牌/未揭票互换、授权座位可见差异） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `opening.rs`、`election.rs`、`legislation.rs`、`test_matrix.py::paired` / `ballots` / `execution` |
| 实验组 B（结构化公开交流与虚假声明） | 留待 #17 | 留待 #17 | 留待 #17 | 留待 #17 | 留待 #17 | 留待 #17 | 当前 `new_game(..., group="B")` 显式返回 `Group` 错误 |
| 四类胜利（五蓝、六红、希特勒当选、希特勒被处决，仅发一次并拒绝后续行动） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `terminal.rs`、`execution.rs`、`test_matrix.py` |

## 信息隔离、随机性与复现验证

- **视角边界（#7）**：
  - 开局成对测试在 7 人局交换隐藏的普通法西斯与希特勒：自由党观察者 `observe`、`legal_actions` 及错误反馈完全一致；普通法西斯观察者的 `known_roles` 正确体现差异。
  - 投票收齐前不泄露他人票值、已投人数、提交顺序或待投名单；不同提交顺序到达相同未揭票状态时，未投票座位的观察完全相同。
  - 立法中只向当前获授权座位返回 `hand`，总统交牌前按固定顺序规范排列（Liberal 在前，Fascist 在后），防止通过弃牌次序传信。
  - 成对处决测试交换被处决者的隐藏身份（自由党 vs 普通法西斯）：存活自由党观察者与公开状态完全一致，知情法西斯同伴在 7–10 人局仍保留其固有 `known_roles` 差异。
  - 调查党籍对希特勒与普通法西斯均只返回 `PartyRevealed("Fascist")`，且不向其他座位泄露。
- **随机性与确定性重放（#12）**：
  - 默认随机起点由外层 `game-sim::resolve_seed`（及 Python `new_game` / `run_random`）从操作系统获取（`OsRng`），`game-core::new_game` 保持纯确定性并要求显式 `Config.seed`；环境种子与随机策略种子相互独立。
  - `step_with_shuffle`、快照和 JSON Lines 完整记录均按实际开局、行动和洗牌结果重新校验；缺失或篡改洗牌记录不会静默回退到种子随机生成。
  - 完整记录每 32 步附完整快照并逐行附 CRC32 校验，跨进程重放与 `from_start` 结果完全一致。
  - `audit.rs` 使用 `proptest` 在 5–10 人局按步核对 6 蓝 11 红守恒、身份名额、出局约束、追踪器上界、手牌张数、合法行动集与观察一致性；`test_random.py` 与 `test_batch.py` 验证超步数上限时留存可重放的 `StepLimit` 异常前缀。
- **跨接口与并行一致性**：
  - `test_parity.py` 在 5–10 人局通过同一手写脚本分别驱动 Rust `game-core` 与 Python `game_python`，逐步核对全部座位观察、合法选项、快照恢复、两种重放方式与完整记录文本。
  - `test_batch.py` 与 `batch.rs` 验证在改变任务顺序、并行度（`workers=1/2/3`）和记录模式（`summary` / `full`）时，按任务标识取回的结果与单局 `run_random` 完全一致。
- **分叉语义限制**：
  - `fork` 与 `restore` 复制决策时点的完整权威状态（含真实身份与此前牌序）。固定真实隐藏状态的分支仅供全知视角复盘与调试，**不得**直接解释为玩家视角行动胜率。

## 可复跑命令

```powershell
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
uv sync --locked --reinstall-package game-python
uv run --locked ruff check tests/python game_python.pyi examples
uv run --locked ruff format --check tests/python game_python.pyi examples
uv run --locked pyright
uv run --locked pytest
uv run --locked python examples/batch.py
```
