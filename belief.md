# 怎样验证身份概率可信

## 按整局留出，按视角重放

建议按时间先后划分训练、校准和测试集，同局所有回合与视角只进一个集合。测试时只提供决策前的公开记录和观察者当时已知的私密信息。固定随机种子，保持可见历史相同，替换相容的隐藏身份或后续记录。若预测改变，优先排查[信息泄漏](https://pmc.ncbi.nlm.nih.gov/articles/PMC10499856/)。

## 分开检验概率和排序

只对未知身份计分。按人数、阶段与角色画[逐类可靠性图](https://research-information.bris.ac.uk/ws/files/219705598/NeurIPS2019_Dirichlet_Calibration_PF.pdf#page=4)，标出每箱样本数。若高概率箱平均预测为 90%，实际频率长期只有 70%，说明高估了该角色。用 [Brier 分数和负对数损失](https://sites.stat.washington.edu/people/raftery/Research/PDF/Gneiting2007jasa.pdf#page=5)与仅按剩余名额分配的基线比较，越低越好。稀有角色另报[精确率–召回率曲线](https://doi.org/10.1371/journal.pone.0118432)和阳性率，评估排序能力。

## 检查整桌身份分配

参考 [DeepRole 的联合信念](https://arxiv.org/abs/1906.02330)，小局可枚举全部身份分配。检查概率非负、总和为 1，违反名额或已知事实的分配概率为 0。对每个座位汇总联合概率，应还原其边际预测。仅查边际不足，例如两人各有一半概率占唯一名额，独立相乘却给两人同时占位 25% 的概率。另按[对数损失](https://sites.stat.washington.edu/people/raftery/Research/PDF/Gneiting2007jasa.pdf#page=5)评估真实整桌分配。
