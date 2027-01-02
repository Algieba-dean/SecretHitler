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
- 行动遵循 Rust serde 枚举表示，例如 `{"Nominate": 1}`，仅接受原生 `dict`、`list`、`str` 与非负 `int`。省略种子或传入 `None` 时自动从操作系统获取。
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

Rust 对应 `game.snapshot()`、`Game::restore(&checkpoint)`、`game.fork()` 与 `game.position()`。外部 JSON 快照和 Python 字典按快照版本 1、规则版本 1 和 A 组校验，重建完整状态并拒绝缺失或多余洗牌；错误会标注 `snapshot position N`。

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

默认步数上限为 `512`（Rust `DEFAULT_MAX_STEPS`）。超时或无合法行动时返回可重放异常（含 `cause`：`StepLimit` 或 `NoLegalAction`）。Rust 入口为 `game_sim::run_random(config, policy_seed, max_steps)`。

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

`workers` 默认 `1`（显式 `None` 等同默认 `1`）。绑定释放 GIL，Rust `game_sim::run_batch` 按提交顺序轮转分派独立线程。默认 `mode="summary"` 不保存完整记录，`mode="full"` 将完整记录写入内存表 `records`。规则拒绝与超步数异常单列在 `anomalies`。
