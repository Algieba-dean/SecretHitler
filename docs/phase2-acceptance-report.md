# 第二阶段正确性验收报告（A/B 跨组，规则版本 1）

本报告记录 [第二阶段 Spec #44](https://github.com/Algieba-dean/SecretHitler/issues/44) 与 [开发票 #54](https://github.com/Algieba-dean/SecretHitler/issues/54) 在 Windows 原生环境下的正确性验收结果，覆盖 [A 组基线 #1](https://github.com/Algieba-dean/SecretHitler/issues/1) 与 [B 组结构化交流 #17](https://github.com/Algieba-dean/SecretHitler/issues/17) 的跨组回归验证。性能基线见独立的 [阶段二 Windows Release 性能基线报告](phase2-performance-baseline.md)。

## 范围与版本

- **规则版本**：`rules = 1`（`Phase` 枚举保持 8 个变体不变）
- **实验组**：`group = "A"`（无交流组，`version: 1` 记录与快照）与 `group = "B"`（结构化交流组，`version: 2` 记录与快照，默认协议 `2:4:4:1`，支持 `compact` `1:2:2:1` / `standard` `2:4:4:1` / `relaxed` `3:6:6:1` 与自定义协议）
- **支持人数**：5、6、7、8、9、10 人
- **平台**：Microsoft Windows 11 专业版 (`10.0.22631`)，x64 CPython 3.12.8，`rustc 1.100.1 (20ddd0171 2026-11-25)`，`cargo 1.100.1 (3acc79c0c 2026-11-05)`，`uv 0.6.10 (f2a2d982b 2025-03-25)`
- **基线提交**：`spec44/integration`（`3504fc6`，含 #45–#54）及本分支双轴代码审查修复（`game-core` / `game-sim`、`tests/python`、`packages/research`）
- **留待后续**：强化学习训练、神经网络、SQLite/Parquet/DuckDB 实验存储、FastAPI 服务与前端界面将在后续阶段实施。

## 自动化验证结果

| 检查项 | 命令 | 结果 |
|---|---|---|
| Rust 格式 | `cargo fmt --all --check` | 通过 |
| Rust 静态检查 | `cargo clippy --workspace --locked --all-targets -- -D warnings` | 通过（0 警告） |
| Rust 单元、集成与属性测试 | `cargo test --workspace --locked` | **89 通过，0 失败**（`game-core` 75，`game-sim` 14，含 A/B 跨组与 `proptest` 随机对局审计） |
| Python 扩展构建 | `uv sync --locked --reinstall-package game-python` | 通过（PyO3 + maturin 1.9.6 锁定构建） |
| Python 静态检查 | `uv run --locked ruff check tests/python game_python.pyi examples packages/research` | 通过（All checks passed!） |
| Python 格式检查 | `uv run --locked ruff format --check tests/python game_python.pyi examples packages/research` | 通过（26 files already formatted） |
| Python 类型检查 | `uv run --locked pyright` | 通过（0 errors, 0 warnings, 0 informations） |
| Python 黑盒验收、研究包与属性测试 | `uv run --locked pytest` | **135 通过，0 失败**（`tests/python` 121，`packages/research/tests` 14） |
| 阶段二端到端演示（确定性双跑） | `uv run --locked python examples/group_b_demo.py` | 通过（退出码 0，双跑输出逐字节一致） |

## 5–10 人 A/B 跨组规则验收矩阵（对照 #1、#17、#44）

所有场景均经统一公开入口（`game-core` / `game-sim` / `game_python` 与 `packages/research` 公开 API）验证。版图不提供的权力记为“不可用已拒”。

| 验收项 | 5 人 | 6 人 | 7 人 | 8 人 | 9 人 | 10 人 | 主要验证来源 |
|---|---|---|---|---|---|---|---|
| A 组规则回归（初始化、非法操作、任期、投票、混乱、当选检查、立法、洗牌、否决、四类胜利） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `test_matrix.py`、`test_parity.py`、`test_chaos.py`、`test_veto.py`、`test_execution.py` |
| A 组 `version: 1` 快照/记录/CRC32 向后兼容 | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `replay_group_b.rs`、`test_record_group_b.py::test_group_a_v1_golden_backward_compatibility` |
| B 组协议校验（`version=1`、零预算拒接、A 组传协议拒接、严格类型边界） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `communication.rs`、`test_communication.py::test_group_b_protocol_config_and_validation` |
| B 组提名/投票/立法旁观与报牌/行政权力顺序讨论圈与提前结束 | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `voting_discussion.rs`、`legislation_executive_discussion.rs`、`test_communication.py` |
| B 组调查党籍权力与权力披露 | 不可用已拒 | 不可用已拒 | 通过 | 通过 | 通过 | 通过 | `intelligence.rs`、`factual_claims.rs`、`test_communication.py` |
| B 组特别选举权力 | 不可用已拒 | 不可用已拒 | 通过 | 通过 | 通过 | 通过 | `special_election.rs`、`legislation_executive_discussion.rs` |
| B 组偷看法案权力与报牌 | 通过 | 通过 | 不可用已拒 | 不可用已拒 | 不可用已拒 | 不可用已拒 | `intelligence.rs`、`test_communication.py::test_group_b_legislation_spectator_claim_executive_and_peek` |
| B 组端到端完整对局（全 10 类消息 + `Silence` + `Refuse`） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `test_communication.py::test_group_b_end_to_end_all_table_sizes`、`audit.rs` |
| B 组 `version: 2` 跨进程重放、周期性快照与独立 `fork()` | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `replay_group_b.rs`、`test_record_group_b.py::test_group_b_record_replays_cross_process`、`examples/group_b_demo.py` |
| B 组批量并发一致性（`workers=1/2/3`、打乱任务序、跨协议与异常保留） | 通过 | 通过 | 通过 | 通过 | 通过 | 通过 | `batch.rs`、`test_batch.py`、`test_random.py` |

## 核心专项验收

### 1. 成对隐私隔离与 `public_id` 零泄漏

- **A 组与 B 组私有状态隔离**：隐藏身份、牌序、弃牌及未揭晓选票在成对替换测试中对未授权座位不可见。
- **B 组私有事件不递增 `public_id`**：`Vote`、`Discard`、`Enact` 等私有或提交前事件不推进 `public_id`，也不写入 `PublicState.discussion`，避免通过编号跳变或讨论缓冲泄露秘密选票数量、顺序或手牌信息。
- **验证来源**：`voting_discussion.rs`、`test_communication.py::test_group_b_nomination_window_and_public_id_parity`、`test_communication.py::test_group_b_voting_window_rounds_and_zero_leakage`、`test_communication.py::test_group_b_factual_claims_zero_leakage_and_ablations`。

### 2. 10 类消息消融与常驻 `Silence` / `Refuse`

- 10 类结构化消息（`policy_claim`、`power_claim`、`identity_claim`、`trust`、`challenge`、`deck_estimate`、`stance`、`proposal`、`inquiry`、`retract`）支持独立开关消融、信封元数据（`reply_to` / `supersedes`）与 `max_messages_per_phase` 上限控制。
- 即使关闭全部 10 类消息，**主动沉默（`Silence`）**与**明确拒答（`Refuse`）**仍保持可用，语义上严格区分于无发言资格。
- **验证来源**：`relational_messages.rs`、`test_communication.py::test_group_b_factual_claims_zero_leakage_and_ablations`、`test_communication.py::test_group_b_max_messages_per_phase_and_full_ten_category_ablation`。

### 3. A 组 `version: 1` 向后兼容性

- A 组黄金快照、JSONL 完整记录、CRC32 校验和与重放语义完全保持 `version: 1`，未因引入 B 组 `comm` / `protocol` 字段而改变序列化输出或行为。
- **验证来源**：`replay_group_b.rs`、`test_record_group_b.py::test_group_a_v1_golden_backward_compatibility`。

### 4. 旁路模型判断记录与隔离验证（#52）

- `research.JudgmentLogger` 支持逐条公开消息（`log_sequential_message`）与同时揭票批次（`log_simultaneous_batch`，不暴露批内顺序）记录 `before` / `after` 五类判断字段（`identity_probs`、`claim_credibility`、`deck_estimate`、`government_eval`、`action_win_rates`），不适用字段显式使用 `not_applicable(reason)` 拒绝裸 `None`/`bool`/`NaN`。
- `research.verify_judgment_isolation` 与 `research.player_view_at` 验证旁路字段不进入核心 JSONL 与玩家 `observe`，并验证从全知记录回看时每位玩家只能看到自身且不晚于当前 `position` / `public_id` / `election` 的历史判断，跨座位读取抛出 `IsolationViolation`。
- **端到端演示捕获并修复的问题**：在运行 352 步 B 组完整记录时，发现 `isolation.py` 的 `_ALLOWED_DECK_ESTIMATE_KEYS` 未包含每 32 步周期性快照内嵌的布尔字段路径 `snapshot.game.comm.protocol.enabled_categories.deck_estimate`，导致合法 v2 快照被误判为侧边字段泄漏。已通过 TDD 流程在 `packages/research/tests/test_research.py` 新增回归测试（先红后绿）并最小化修复 `packages/research/src/research/isolation.py`。

### 5. 离线交流指标与隐蔽传信标记（#53）

- `research.analyze_game` 与 `research.analyze_games` 对完整 B 组 `version: 2` 记录（及可选旁路判断）离线计算：可验证报牌/权力声明欺骗率与胜率差（排除 `trust` 声明）、三态沉默统计（无资格 / 明确拒答 / 主动沉默）、立场与行动承诺兑现率、表述一致性与溯源链、公开信任度变化、指控准确率、投票意向背离率、讨论预算与方向统计，以及三类隐蔽传信标记（极端信任集中、异常沉默模式、方向选择偏斜）。
- `research.metrics_to_flat_rows` 输出标量扁平化行供后续 Parquet/DuckDB 入库；A 组 `version: 1` 记录被明确拒绝。
- **验证来源**：`packages/research/tests/test_metrics.py`、`examples/group_b_demo.py`。

## 端到端演示实测输出

执行 `uv run --locked python examples/group_b_demo.py`（默认 `--seed 31 --policy-seed 17`，串联 `run_batch`、`run_random` 一致性、v2 JSONL 落盘、跨进程 `load_record`、独立 `fork()`、`JudgmentLogger` 顺序/批次/`not_applicable` 记录、`verify_judgment_isolation`、`player_view_at`、`analyze_game`/`analyze_games`/`metrics_to_flat_rows`），连续执行两次输出完全一致，退出码 0：

```text
cross-process replay verified: 352 steps
b-5 {'winner': 'Fascist', 'reason': 'HitlerElected'} 383 actions
b-6 {'winner': 'Fascist', 'reason': 'SixFascist'} 636 actions
b-7 {'winner': 'Fascist', 'reason': 'HitlerElected'} 352 actions
single-vs-batch parity verified: 352 steps
independent fork verified: original={'ChooseDirection': 'Clockwise'} branch={'ChooseDirection': 'CounterClockwise'}
sidecar judgments verified: 28 records (speak_pos=2, reveal_pos=32)
isolation verified: positions=353 seats=7 judgments=28 seat0_own_at_speak=2
metrics verified: b-7 claims=17 deceptive=12 silence=21/231 refuse=22 commitments=12 trust=16 batch_games=3 flat_rows=3 any_flagged=False
```

## 可复跑命令

```powershell
powershell -ExecutionPolicy Bypass -File scripts/check.ps1
uv run --locked python examples/group_b_demo.py
powershell -ExecutionPolicy Bypass -File scripts/baseline.ps1
```