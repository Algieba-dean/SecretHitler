# 如何设计跨对手的自博弈评测

**过拟合。** [Lanctot 等的联合策略相关性指标](https://papers.neurips.cc/paper/7007-a-unified-game-theoretic-approach-to-multiagent-reinforcement-learning.pdf#page=5)比较共同训练组合（对角线）和独立训练组合（非对角线）的平均回报。建议冻结多个训练种子和历史版本，按人数、身份分层，复用发牌并轮换座位。以共同训练组为基准，分别只换队友、只换对手、两边都换，报告各阵营胜率变化（百分点）及配对置信区间。仅换对手时掉分，才有较直接的对手依赖证据。

**私有惯例。** [Hu 等图 4、5](https://proceedings.mlr.press/v119/hu20a/hu20a.pdf#page=6)将双人合作游戏的交叉配对得分与提示后的动作分布对照。建议在相同可见局面下比较不同队友对同一发言的投票反应。掉分本身不能证明存在暗号。另留出不同训练方法的队友，[Nekoei 等](https://proceedings.mlr.press/v232/nekoei23b.html)发现跨方法配合仍可能失效。

**循环克制。** [Balduzzi 等](https://proceedings.mlr.press/v97/balduzzi19a/balduzzi19a.pdf#page=3)说明在双人对称零和博弈中，击败上一版未必能击败更早版本。建议固定其余席位策略，让两版本互换敌对席位，按双方各打一次同一阵营的胜率差画有向图，检查 A 胜 B、B 胜 C、C 胜 A。仅将差值区间排除零的边计入候选环。结果依赖其余席位组合，不能据此推断多人全局排名或均衡。
