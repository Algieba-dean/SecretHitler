# Python 对局接口、重放与批量模拟

本文收录 `game_python` 的可运行用法示例与语义边界。环境安装与统一检查见 [开发与技术栈](engineering.md)，类型签名见根目录 [game_python.pyi](../game_python.pyi)。

## 创建对局与逐步操作

```python
from game_python import new_game

game = new_game(5, rules=1, group="A", seed=7)
president = game.observe(0)["public"]["president"]
game.step(president, game.legal_actions(president)[0])
for seat in range(5):
    view = game.step(seat, {"Vote": "Yes"})
print(view["public"]["last_government"], view["legal_actions"])
```

- `game` 仅交给可信控制器。策略只接收自己的 `observe(seat)` 或 `step(...)` 返回值（均含 `legal_actions`）。
- 行动遵循 Rust serde 枚举表示，例如 `{"Nominate": 1}`，仅接受原生 `dict`、`list`、`str` 与 `int`（支持有符号整数以承接 B 组 `−100..=+100` 公开信任度，拒绝 `bool`、小数与子类）。省略种子或传入 `None` 时自动从操作系统获取。
- 格式错误抛出 `ValueError("InvalidInput")`，规则错误沿用核心错误名（如 `ValueError("IllegalAction")`）。
- `step_with_shuffle(seat, action, order)` 可在触发洗牌的一步指定自顶到底的新牌序；`policies()`、`shuffles()`、`seed()`、`opening()` 仅供控制器审计。
- Rust 侧 `game-core::new_game` 保持纯确定性，要求显式提供 `Config.seed`（缺失返回 `Error::Seed`）；`game-sim::resolve_seed` 与 Python 入口在省略种子时自动取种。

## 快照恢复与独立分叉

可信控制器可在任意行动前保存完整快照。位置从 0 开始，每次成功行动加一，包括尚未揭晓的每张选票。固定真实身份和牌序的分支只用于全知视角复盘，**不能**直接解释为玩家视角行动胜率。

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

Rust 对应 `game.snapshot()`、`Game::restore(&checkpoint)`、`game.fork()` 与 `game.position()`。外部 JSON 快照和 Python 字典按组校验：A 组使用 `version: 1`（无 `protocol`），B 组使用 `version: 2`（携带 `protocol`），重建完整状态并拒绝缺失或多余洗牌；错误会标注 `snapshot position N`。

## 保存与跨进程重放完整记录

`game.record()` 生成 UTF-8 JSON Lines 文本（含私有数据，每 32 步附完整快照与 CRC32）；只需统计时使用 `game.summary()`（`kind="summary"`、`replayable=false`）。

```python
from pathlib import Path
from game_python import load_record, new_game

game = new_game(5)
p = game.opening()["president"]
game.step(p, game.legal_actions(p)[0])
game.step(0, {"Vote": "Yes"})
Path("game.jsonl").write_text(game.record(), encoding="utf-8")

replay = load_record(Path("game.jsonl").read_text(encoding="utf-8"))
branch = replay.at(1)
branch.step(0, {"Vote": "No"})
assert replay.at(2).observe(0)["history"][-1] == {"Voted": "Yes"}
assert replay.from_start(2).observe(0) == replay.at(2).observe(0)
```

Rust 对应 `Game::record()`、`Game::summary()` 与 `Replay::load(&text)`。`at(i)` 从最近快照最多再推进 31 步，`from_start(i)` 从开局重放。损坏、篡改或位置越界会抛出带 `record position N` 的错误，禁止静默重新随机。

## 随机单局与异常复现

```python
import json
from pathlib import Path
from game_python import load_record, run_random

game, policy_seed, failure = run_random(8, seed=7, policy_seed=19, max_steps=35)
if failure is not None:
    Path("failure.json").write_text(json.dumps(failure), encoding="utf-8")
    loaded = json.loads(Path("failure.json").read_text(encoding="utf-8"))
    prefix = load_record(loaded["record"]).at(loaded["position"])
    print(loaded["cause"], loaded["actual"], prefix.outcome())
```

默认步数上限为 A 组 `512`（`DEFAULT_MAX_STEPS`）、B 组 `4096`（`DEFAULT_MAX_STEPS_GROUP_B`），可通过 `max_steps` 显式覆盖。超时或无合法行动时返回可重放异常（含 `cause`：`StepLimit` 或 `NoLegalAction`）。Rust 入口为 `game_sim::run_random(config, policy_seed, max_steps)`。

## 批量并行模拟

```python
from game_python import load_record, run_batch

stats = run_batch(players=7, games=100, workers=4)
print(len(stats["results"]), len(stats["anomalies"]))

tasks = {
    "first": {"players": 7, "seed": 31, "policy_seed": 17},
    "second": {"players": 10, "seed": 32, "policy_seed": 18},
}
batch = run_batch(tasks, workers=2, mode="full")
row = batch["results"]["first"]
replay = load_record(batch["records"][row["record_ref"]])
```

`workers` 默认 `1`（显式 `None` 等同默认 `1`）。绑定释放 GIL，Rust `game_sim::run_batch` 按提交顺序轮转分派独立线程。默认 `mode="summary"` 不保存完整记录，`mode="full"` 将完整记录写入内存表 `records`。规则拒绝与超步数异常单列在 `anomalies`。紧凑模式 `run_batch(players=..., games=..., group="B", protocol=...)` 同样支持切换实验组与协议。

## 结构化交流组（B）契约速查

```python
from game_python import new_game

protocol = {
    "version": 1,
    "nomination_rounds": 1,
    "voting_rounds": 2,
    "executive_rounds": 2,
    "legislation_spectator_rounds": 1,
    "enabled_categories": {
        "policy_claim": True,
        "power_claim": True,
        "identity_claim": True,
        "trust": True,
        "challenge": True,
        "deck_estimate": True,
        "stance": True,
        "proposal": True,
        "inquiry": True,
        "retract": True,
    },
    "max_messages_per_phase": None,
}
game = new_game(7, group="B", protocol=protocol, seed=7)
obs = game.observe(game.opening()["president"])
# obs["public"]["discussion"] -> {public_id, election, legislation_id, subphase, round, max_rounds, direction, speaker, claim_role}
# 发言轮 obs["speech_options"] -> {in_claim_window, enabled_categories, claimable_legislations, claimable_powers,
#   living_targets, all_targets, trust_range, deck_estimate_range, reply_to_ids, supersedes_ids, referenceable_public_id_max}
```

- **动作与信封**：除基础动作外新增 `{"ChooseDirection": "Clockwise" | "CounterClockwise"}`、`"Wait"`、`{"Speak": {"body": ..., "reply_to": int | None, "supersedes": int | None}}`。常驻 `body` 为 `"Silence"`、`"Refuse"`；10 类可消融载荷为 `PolicyClaim`、`PowerClaim`（`Investigate`/`Peek`）、`IdentityClaim`、`Trust`（`score` ∈ `[-100, 100]`）、`Challenge`（`Accuse`/`Defend`/`QuestionClaim`/`Contradiction`）、`DeckEstimate`（`0..=6`）、`Stance`（`Candidate`/`Government`/`VoteIntent`）、`Proposal`（`Suggest`/`Commit`，不含 `Peek`）、`Inquiry`、`Retract`。
- **v2 JSONL 记录**：记录头含 `version: 2`、`group: "B"` 与 `protocol`；每帧含 `position`、`public_id`、`election`、`seat`、`action`、`events`、`outcome`、`shuffle`（及每 32 步可选 `snapshot`）与 `crc32`。A 组保持 `version: 1` 不含上述可选字段。

## 研究分析包（`packages/research`）

`packages/research` 是纯 Python 工作区包（仅依赖标准库与 `game_python`），顶层入口与完整端到端示例见 [examples/group_b_demo.py](../examples/group_b_demo.py)。

- **旁路模型判断记录**：`JudgmentLogger`（`log_sequential_message` 单条前后 / `log_simultaneous_batch` 整批前后）、`not_applicable(reason)` / `NOT_APPLICABLE`（与合法 `0.0` 区分）、`write_judgments_jsonl` / `read_judgments_jsonl`、`to_flat_rows`。
- **视角与隔离校验**：`verify_judgment_isolation(record_text, judgments)`（校验核心记录、观察输出与全知→玩家回看均不泄漏未来事件或他人私有判断）、`player_view_at(record_text, judgments, position, seat)`。
- **离线交流指标分析**：`analyze_game(record_text, judgments=..., ...)`、`analyze_games(inputs, thresholds=...)`（支持 `cohort`、`seat_rotation`、`budget_profile` 分组汇总）、`metrics_to_flat_rows(report)`、`CovertSignalThresholds`。
