# Secret Hitler 双方策略研究

通过多智能体强化学习研究隐藏身份、信任和欺骗对双方决策的影响。计划对比无交流组与允许虚假声明的结构化交流组，结合玩家视角分析身份概率与行动胜率。

## 当前进度

Rust 规则核心支持 5–10 人无交流组（A）。Python 可逐步操作对局、运行随机合法玩家、保存完整记录、重放和分叉。结构化交流组（B）和模型训练尚未实现。

## 在 Windows 上复盘一局

准备 x64 CPython 3.12、uv、Rust stable MSVC、Visual Studio C++ 桌面开发工具和 Windows SDK。详见[构建与检查说明](docs/engineering.md)。在仓库根目录用 PowerShell 依次运行以下命令，每行 Python 命令都启动新进程。

```powershell
uv sync --locked --reinstall-package game-python
uv run --locked python examples/replay.py play target/game.jsonl --players 7 --seed 7 --policy-seed 19
uv run --locked python examples/replay.py view target/game.jsonl --position 2 --seat 0
uv run --locked python examples/replay.py view target/game.jsonl --position 2 --seat 1
uv run --locked python examples/replay.py fork target/game.jsonl target/branch.jsonl --before 3
uv run --locked python examples/replay.py view target/branch.jsonl --position 3 --seat 1
```

- `play` 保存完整记录并输出环境种子、策略种子与结果摘要。省略两种种子可随机开局。输出文件会覆盖同名旧文件。
- `view` 按已接受行动数定位。位置 0 是开局，位置 2 已提名并收到第一张票。此时座位 0 能看到自己投的票，座位 1 的历史只有提名。将位置改为 9999 可看到越界诊断 `record position 9999: out of range`。
- `fork` 在第 3 个行动前恢复，保留座位 0 的未揭选票，改投座位 1 的票。此后各座位每次取当前第一个合法选项，直到终局。命令另存分支、从头重放原局，并输出两局摘要。指定只有一个选项的行动会报错。

完整记录、种子和分叉输出含私有信息，仅供本地可信控制器使用。策略只应收到自己座位的观察和合法行动。上述分支固定真实身份和此前牌序，不能直接估算玩家视角行动胜率。

## 复验

```powershell
cargo test --locked --workspace
uv run --locked pytest tests/python/test_walkthrough.py tests/python/test_parity.py
```

第二条命令验证跨进程复盘和改选，并通过 Cargo 调用 Rust 对照程序。六种人数的手写脚本覆盖全部 A 组行动，逐步核对各座位观察、合法选项、快照恢复和两种重放方式，比较完整事件记录，并验证第六张法西斯法案触发终局。切换工作树或修改 Rust 代码后先重新执行上面的 `uv sync`。

## 规则与设计

- [完整规则验收规格（GitHub #1）](https://github.com/Algieba-dean/SecretHitler/issues/1)
- [第一阶段开发规格：Rust 规则引擎与 Python 批量模拟、重放和分叉](https://github.com/Algieba-dean/SecretHitler/issues/27)
- [Python 接口与复盘示例](docs/python-api.md)
- [阶段一正确性验收报告（A 组）](docs/acceptance-report.md)
- [Windows Release 性能基线报告](docs/performance-baseline.md)
- [结构化交流推荐规则](docs/recommended-rules.md)
- [研究术语表](GLOSSARY.md)
- [开发与技术栈](docs/engineering.md)

## 来源与署名

[Secret Hitler](https://www.secrethitler.com/) 由 Mike Boxleiter、Tommy Maranges 和 Mac Schubert 创作。本项目为非官方研究，依据[英文规则书](https://www.secrethitler.com/assets/Secret_Hitler_Rules.pdf)和中文实体说明书整理中文验收场景，并单列实验限制与项目约定。规则改编内容沿用 [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/)。
