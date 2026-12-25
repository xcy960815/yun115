# 多 AI 协作与 Git

- 开始先看 `git status --short`、目标文件差异和相关调用方；结束再核对差异。工作区不干净不是停止条件，但必须保护已有修改。
- 同一项目可能有功能、样式、文档三条工作线；优先限定文件和区域。文件归属不清时检查差异，不凭作者身份或最后修改时间猜测。
- 发现新的并发修改时基于最新内容做最小补丁；不覆盖整文件、不顺手格式化别人的差异。不能可靠合并同段行为时再问用户。
- 不用 `git reset --hard`、`git clean`、强推或还原无关文件清理工作区；不用 stash 隐藏其他 AI 的工作。
- 未要求时不提交或推送。已授权时只暂存本轮自己的文件/差异；同一文件混有他人改动时按块暂存，不能用 `git add .` 收进全部工作。
- 新建分支默认 `codex/` 前缀。已有分支不为普通局部任务强制切换。
- 提交前核对暂存内容与 hooks；格式或测试失败先判断来自本轮还是既有改动，不绕过 hooks，也不扩大无关修复。
- 推送前核对远端、分支及待推送提交。Git 推送单位是提交，不能按文件推送；“只推本轮文件”意味着隔离提交且不顺带推出无关提交，存在冲突时说明限制。

交付只说明自身改动和实际验证，不把其他 AI 的功能进展或历史测试当作本轮成果。

## 分支与 PR 合并

- 后续分支合入默认分支 `main` 统一使用 **Merge commit**，保留源分支原始提交和合并节点，使提交图明确显示分支汇入主线。
- GitHub PR 选择 **Create a merge commit / Merge pull request**（`gh pr merge --merge`），不使用 **Squash and merge** 或 **Rebase and merge**。
- 本地合并分支使用 `git merge --no-ff <分支名>`，即使可以快进也保留合并节点。

## 固定提交身份

本项目提交身份统一使用：

```text
xcy960815 <18763006837@163.com>
```

执行已授权提交前核查：

```bash
git config user.name
git config user.email
git var GIT_AUTHOR_IDENT
git var GIT_COMMITTER_IDENT
```

若出现本机临时身份（如 `opera@macbookpro16.lan`、`Alikaaa`、`MacBook-Pro` 等），先在本仓库修正：

```bash
git config user.name xcy960815
git config user.email 18763006837@163.com
```

## 禁止 AI 协作者尾注

commit 只能归属于项目维护者本人，严禁在 commit message 中加入任何 AI 协作者、生成器或工具尾注：

```text
Co-Authored-By: ...
Generated with ...
noreply@anthropic.com
cursoragent@cursor.com
```

## 本地 Hook

项目使用 Husky：

- `.husky/pre-commit`：执行 `npx lint-staged`（ESLint + Prettier）和 `cargo fmt --manifest-path src-tauri/Cargo.toml --all --check`。
- `.husky/commit-msg`：执行 `npx --no -- commitlint --edit ${1}`，校验 Conventional Commits 规范。

不要删除或绕过现有钩子；提交失败时先修复本轮问题（必要时显式补充 `PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$PATH"`）。

## 推送前检查

推送前核查待推送提交是否混入 AI 尾注或异常身份：

```bash
git log origin/main..HEAD --format='%an <%ae>%n%cn <%ce>%n%B' \
  | rg -n 'Claude|claude|anthropic|Cursor|cursoragent|Co-Authored-By|Co-authored-by|Generated with'
```

检查无输出后再推送。

## 网络回退命令

`origin` 当前为 HTTPS 地址 `https://github.com/xcy960815/yun115.git`。普通 `git push` 出现 HTTP/2 framing layer 错误、连接超时或重置时，临时改用 HTTP/1.1 重试：

```bash
git -c http.version=HTTP/1.1 push origin HEAD
```

若后续使用 SSH 通道且 22 端口被拦截，可临时改走 GitHub 官方 SSH over 443（不修改 `~/.ssh/config` 或 `origin`）：

```bash
GIT_SSH_COMMAND="ssh -o BatchMode=yes -o ConnectTimeout=10 -o StrictHostKeyChecking=accept-new -o HostName=ssh.github.com -o Port=443" git push origin HEAD
```
