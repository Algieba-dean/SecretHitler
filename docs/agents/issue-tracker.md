# GitHub Issues

议题与规格以 [Algieba-dean/SecretHitler 的 GitHub Issues](https://github.com/Algieba-dean/SecretHitler/issues) 为准。
每次会话首次发布前运行 `gh repo view -R Algieba-dean/SecretHitler --json nameWithOwner`，目标不符时先确认。
通过 `gh issue create` 发布，`gh issue view <n> --comments` 读取讨论，
`gh issue list` 筛选，`gh issue edit` 更新标签。关闭前用 `gh issue comment` 记录结论。
在 Windows PowerShell 5.1 中操作时遵循以下约定：
- `.git` 所有权不一致时，始终显式传递 `-R Algieba-dean/SecretHitler`；
- 批量读取多张议题或核对状态时，优先使用单次 `gh issue list -R Algieba-dean/SecretHitler --state all --json number,title,state | ConvertFrom-Json`，避免逐条循环 `gh issue view`；
- 用 `| ConvertFrom-Json` 过滤 JSON 输出，避免 `--jq` 的原生引号被 PowerShell 5.1 剥离；
- 传递含反引号的多行中文评论时，写入无 BOM UTF-8 文件并配合 `--body-file`（或单引号 here-string `@' ... '@`）。
本地 `.issues` 的旧编号不能直接当作 GitHub 编号。迁移前先查重。

**PRs as a request surface: no.**

## Wayfinding operations

地图使用 `wayfinder:map`。子议题按类型只用 `wayfinder:research`、
`wayfinder:grilling`、`wayfinder:prototype` 或 `wayfinder:task`。
通过 `gh issue edit <map> --add-sub-issue <child>` 建立父子关系，
通过 `gh issue edit <child> --add-blocked-by <blocker>` 设置依赖。
按地图顺序从 `sub_issues` 中选择首个开放、未指派且无开放阻塞项的子议题。
先用 `gh issue edit <n> --add-assignee @me` 认领。
解决后先评论，再关闭，最后在地图的 `Decisions so far` 中加入标题链接和摘要。
