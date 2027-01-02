# 变人数观察编码、序列记忆与因子化交流动作调研

本文面向 Secret Hitler 多智能体强化学习（5–10 人可变人数、循环座位对称性、A 组 ~50–100 步 / B 组 ~400–1000 步部分可观测轨迹、单卡 RTX 4090 24 GB Windows 11 PyTorch），围绕观察编码、序列记忆、因子化动作头及动作频率失衡四项决策整理一手文献依据与工程映射。

## 1. 变人数与座位等变观察编码

若按固定 10 槽位拼接绝对座位 ID 喂给 MLP，5–9 人局不仅浪费参数，还会破坏座位对称性，诱发自博弈对特定座位索引形成脆弱约定。[Other-Play](https://arxiv.org/abs/2003.02979) 证明，利用游戏已知对称性可防止智能体锁死在任意对称破缺的私有习惯上，提升对未知搭档的泛化。[Deep Sets](https://arxiv.org/abs/1703.06114) 给出置换不变函数的标准分解 $\rho(\sum_{x \in X}\phi(x))$，但纯池化难以直接刻画“总统—总理—调查对象—发言者”之间的两两交互。[Set Transformer](https://arxiv.org/abs/1810.00825) 与 [Relational Deep RL](https://arxiv.org/abs/1806.01830) 使用实体级多头自注意力（SAB）显式建模实体间关系，且在实体数 $n \le 10$ 时 $O(n^2)$ 开销极小，无需引入诱导点（ISAB）。结合 [Relative Position Representations](https://arxiv.org/abs/1803.02155)，可将座位间循环有向距离 $(j - i) \bmod N$ 及发言队列相对偏移注入注意力偏置，既保留桌面顺/逆时针结构，又跨 5–10 人共享参数。

| 方案 | 变人数支持 | 座位对称性 | 两两关系建模 | 4090 批量开销 | 适用位置 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 固定槽位 MLP | 弱（补零） | 无 | 隐式、易过拟合 | 极低 | 仅 `public` 全局标量 / `hand` |
| Deep Sets 池化 | 原生 | 完全置换不变 | 弱（瓶颈在聚合） | 极低 | 轻量对照基线 |
| 实体 Transformer + 循环相对偏置 | 原生（`seat_mask`） | 等变（循环平移） | 强（显式注意力） | 低（$n \le 10$） | `known_roles`/玩家状态/`Spoken` |

- **Secret Hitler `Observation` 映射**：全局 `public`（法案轨、选举计数、阶段、上届政府、讨论状态）与 `hand`（0–3 张政策）编码为 `[GLOBAL]` token；每个在局座位编码为 `[SEAT_k]` token（含存活、已知角色、当前/上届职权、投票/提名关联及发言统计），配合 `valid_seat_mask` 屏蔽空槽与已处决目标约束；相对距离矩阵写入注意力偏置。注意 [Multi-Agent Transformer (MAT)](https://arxiv.org/abs/2205.14953) 虽将多智能体决策建模为序列分解，但其单调改进前提依赖合作式全局状态分解，不能直接套用于隐藏身份的竞争/混合动机局，仅可借鉴其按决策顺序条件化编码的思想。

## 2. 序列记忆主干（400–1000 步）

部分可观测历史在 A 组约 50–100 条事件、B 组含 `Spoken` 后达 400–1000 条。[Recurrent Model-Free RL for POMDPs](https://arxiv.org/abs/2110.05038) 表明调优后的 GRU/LSTM 在许多 POMDP 上仍是极强基线；[OpenAI Five](https://arxiv.org/abs/1912.06680) 亦以单层大隐维 LSTM 支撑约两万步的不完美信息对局。在长程精确回忆方面，[Transformer-XL](https://arxiv.org/abs/1901.02860) 通过段级状态缓存与相对位置编码打破定长窗口限制，[GTrXL](https://arxiv.org/abs/1910.06764) 将残差替换为 GRU 式门控以稳定 RL 梯度。但 [Memory Gym](https://arxiv.org/abs/2309.17207) 的对照实验发现：TrXL（辅以观测重构）在有限任务占优，而在动态延长任务中 GRU 反而显著胜出，说明注意力缓存面临陈旧隐状态与分布漂移风险。

线性时间状态空间模型 [Mamba](https://arxiv.org/abs/2312.00752) 与 [Mamba-2](https://arxiv.org/abs/2405.21060) 将选择性递推与硬件友好分块矩阵乘统一（SSD 核心较 Mamba 快 2–8×）。在 PPO 架构横评 [RLBenchNet](https://arxiv.org/abs/2505.15040) 中，GRU/LSTM 在中等记忆需求下最稳健，Mamba 吞吐可达 LSTM 的约 4.5×、GRU 的约 3.9×，而最难长记忆任务仅 TrXL、GTrXL 与 Mamba-2 解出，且 Mamba-2 显存占用最高比 TrXL 低约 8×。

| 主干 | 推理复杂度/步 | 精确回查历史事件 | Windows/PyTorch 落地风险 | 采样与训练瓶颈 |
| :--- | :--- | :--- | :--- | :--- |
| GRU / LSTM | $O(d^2)$，定长状态 | 弱（易覆盖早期声明） | 极低（cuDNN 原生） | 截断 BPTT 短视，易忘首轮发牌声明 |
| 因果 Transformer / KV 缓存 | $O(Ld)$，显存随 $L$ 增 | 极强（直接寻址） | 低（Flash/SDPA） | 大并发下 KV 显存膨胀；RL 训练不稳定 |
| GTrXL（滑窗缓存） | $O(Wd)$，定长窗 | 强（窗内精确） | 中 | 截断边界与陈旧缓存需严格管理 |
| Mamba-2 | $O(dN)$，定长状态 | 中–强（压缩状态） | **高**（CUDA 扩展编译） | Windows 11 依赖链脆，需核实纯 PyTorch 回退速度 |

- **BPTT/截断与选型建议**：B 组每条事件均追加至 `history`，但每回合真正关键的发牌、查验与矛盾声明可能跨越数百步。截断窗口若仅覆盖最近 64 步，循环主干会丢失“第一轮政府声称发了什么”。工程上建议：① **基线**采用 GRU（或混合：事件表先经轻量编码，再配合“每玩家摘要槽 + GRU”），A 组优先完整轨迹 BPTT，B 组若截断则引入隐藏状态 warm-up（burn-in，不回传梯度）缓解表征漂移；② **升级对照**采用 2–4 层 GTrXL 或按“结构化关键事件（政府/查验/声明）+ 最近窗口”做 KV 缓存，直接在单卡 24 GB 内支持数百局并行；③ Mamba-2 仅在 Windows CUDA kernel 基准验证吞吐显著优于 SDPA/GRU 后作为实验分支引入。

## 3. 因子化/自回归动作头与引用指针

基础博弈动作（`legal_actions` ≤ 10）可直接经单层掩码 Categorical 头输出，无需强行展开。B 组 `Speech` 含 10 类结构化语义、`Silence`/`Refuse` 及可选 `reply_to`/`supersedes` 引用，若展平将引发组合爆炸。[Action Branching](https://arxiv.org/abs/1711.08946) 通过共享主干将维度从 $n^N$ 压至 $n \times N$，但无法表达“先选言论类型，再依据类型决定目标座位、政策组合与引用对象”的强依赖。因此更适配 [AlphaStar](https://doi.org/10.1038/s41586-019-1724-z) 的**自回归动作头**：按固定顺序采样 `step_mode (base / speak / silence)` → `speech_category` → `slots (seat/policy/trust/...)` → `reply_to` → `supersedes`，每一步将已选子动作 embedding 回馈至下一子头并读取 `speech_options` 施加动态掩码。[Invalid Action Masking](https://arxiv.org/abs/2006.14171) 从理论上证实：在策略梯度中直接将非法 logit 置为 $-\infty$ 是严格合法的状态依赖变换，且在非法动作占比高时远胜于负奖励惩罚。

- **`reply_to` / `supersedes` 指针选择**：`public_id` 数量随对局动态增长且与绝对位置无关，正契合 [Pointer Networks](https://arxiv.org/abs/1506.03134) 与 [Neural Combinatorial Optimization with RL](https://arxiv.org/abs/1611.09940) 的注意力指针机制：用当前子头状态 $q$ 对所有合法候选 `Spoken` 事件编码 $k_j$（外加一个可学习的 `None` 哨兵向量）计算双线性/缩放点积分数，并对不合法或已过期引用施加掩码。为控制并发显存，可只对最近 $K$ 条或每座位最近若干条合法 `public_id` 建立候选集（保留被引用链路与未撤回声明）。
- **`Trust` 有界整数 `[-100, +100]` 参数化**：[Chou et al. (2017)](https://proceedings.mlr.press/v70/chou17a.html) 指出对有界动作使用裁剪高斯会在边界处引入梯度偏差，而 Beta 分布天生有界无偏。但 `Trust` 属离散有序整数且在策略语境中常呈双峰（强信任/强怀疑/中立 0），[Discretizing Continuous Action Space](https://arxiv.org/abs/1901.10500) 证明在 PPO 等 on-policy 算法中，**离散分桶 Categorical（如 9/11/21 档均匀或近零加密）配合有序参数化**往往比单峰高斯更易探索且能表达多峰意图；Beta 分布仅作连续对照选项。

## 4. 动作频率失衡与策略梯度稳定性

B 组中 `Speak` 步占总步数约 70–85%，且属于“廉价信号”——单步本身无即时收益，仅通过影响后续选举、投票与立法间接地获得终局稀疏奖励。[RIAL/DIAL](https://arxiv.org/abs/1605.06676) 已指出纯靠延迟标量奖励经 RL 端到端优化离散通信极难完成信用分配；[CICERO](https://www.science.org/doi/10.1126/science.ade9097) 亦通过解耦战略推理与表达生成来缓解该问题。若直接套用标准 [PPO](https://arxiv.org/abs/1707.06347) / [MAPPO](https://arxiv.org/abs/2103.01955) 并将所有时间步等权平均，会出现三类隐患：

1. **联合对数概率与子头掩码失配**：按 [PPO 37 项实现细节](https://iclr-blog-track.github.io/2022/03/25/ppo-implementation-details/)，多离散动作的对数概率应按实际激活的子头求和：
   $$\log \pi_\theta(a_t \mid o_t) = \sum_{h \in \mathcal{H}_{\text{active}}(a_t)} \log \pi_\theta^{(h)}\!\left(a_t^{(h)} \mid o_t, a_t^{(<h)}\right)$$
   未激活或仅剩唯一合法项（如 `Silence` 唯一分支、无合法 `reply_to`）的子头必须置掩码，其 log-prob 与 entropy 均为 0，否则会污染重要性比率 $r_t(\theta)$ 与熵奖励。
2. **熵正则淹没与坍缩**：各子头有效基数悬殊（`Vote` 仅 2 项，`speech_category` 12 项，`reply_to` 可达数十项）。直接对子头熵无差别求和会让 `Speak` 的高熵项主导总梯度，或迫使高自由度发言长期随机而关键 `Discard`/`Execute` 过早收敛。应按**动作类型与子头分别配置熵系数**（或按 $\log |\mathcal{A}_h|$ 归一化），并对 `base` 关键步与 `speak` 步分开监控 KL 散度、clip fraction 与归一化熵。
3. **步类型损失权重与工程核验**：minibatch 内若按步等权聚合，`base` 关键博弈步仅占 15–30% 的策略梯度权重。可对比两套方案：① 按 `step_type` 分层计算策略损失后再加权（确保 `base` 与 `speak` 各自保持稳定梯度尺度）；② 在价值函数与 GAE 侧保持时间步真实转移不变，仅在 actor 侧做分层优势/熵归一化。同时遵循 [Andrychowicz et al. (2021)](https://arxiv.org/abs/2006.05990) 的大规模实证结论：优先保证观察归一化与正交初始化，不必执着于 value-loss clipping（实证收益微弱）。

## 5. 推荐落地路线与最小消融

| 阶段 | 编码器 | 记忆主干 | 动作头 | 训练稳定性护栏 |
| :--- | :--- | :--- | :--- | :--- |
| P0（A 组闭环） | 实体 Transformer + 循环相对偏置 | GRU（完整轨迹） | 单层掩码 Categorical | 分阶段 KL/熵监控 + 非法掩码核验 |
| P1（B 组基线） | 同上 + `Spoken` 事件嵌入 | GRU + 玩家摘要槽（burn-in） | 自回归子头 + Pointer + 离散 `Trust` 桶 | 激活子头掩码 log-prob + 分头熵系数 |
| P2（长记忆消融） | 同上 | GTrXL / 关键事件 KV 缓存（可选测 Mamba-2） | 同上 | 对比 400–1000 步首轮声明追责准确率与 4090 吞吐 |

建议在进入大规模自博弈前，先做两项合成单测：① **座位循环置换等变性测试**（旋转桌面座位编号，检查策略分布是否同步旋转）；② **自回归联合概率与掩码梯度测试**（确认唯一合法子头熵为 0、未激活子头梯度为 0、`reply_to` 指针仅在合法 `public_id` 上分配概率）。
